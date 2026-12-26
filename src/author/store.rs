use super::{BASE, Bytes, MAX, Program, R, Value, compile, edit, json, layout, pin, reads, replay};
use std::{
    collections::BTreeSet,
    fs,
    io::{Read, Write},
    path::Path,
    process::Command,
};

const DIR: &str = "ci/inputs/";
include!("store/projection.rs");
fn command(args: &[&str]) -> R<Vec<u8>> {
    let res = Command::new("git")
        .args(["--no-replace-objects", "--literal-pathspecs"])
        .args(args)
        .output()
        .map_err(|_| (11, 0))?;
    if !res.status.success() {
        return Err((11, 1));
    }
    Ok(res.stdout)
}
fn paths(args: &[&str]) -> R<Vec<String>> {
    command(args)?
        .split(|&b| b == 0)
        .filter(|p| !p.is_empty())
        .map(|p| String::from_utf8(p.to_owned()).map_err(|_| (27, 0)))
        .collect()
}
fn targets() -> R<BTreeSet<String>> {
    let mut files = BTreeSet::new();
    let changed = paths(&[
        "diff",
        "--no-ext-diff",
        "--no-textconv",
        "--name-only",
        "--no-renames",
        "-z",
        BASE,
        "--",
    ])?;
    let other = paths(&["ls-files", "-z", "--others", "--exclude-standard"])?;
    let inputs = paths(&["ls-files", "-z", "--cached", "--", DIR])?;
    for path in changed.into_iter().chain(other).chain(inputs) {
        if let Some(rest) = path.strip_prefix(DIR) {
            let source = rest.strip_suffix(".z").ok_or((27, 1))?;
            files.insert(source.to_owned());
        } else if path.to_ascii_lowercase().ends_with(".json") {
            files.insert(path);
        }
    }
    Ok(files)
}

fn validate(path: &str) -> R<()> {
    if !path.ends_with(".json") {
        return Err((27, 0));
    }
    validate_input(path)
}
fn validate_input(path: &str) -> R<()> {
    if path.len() > 384
        || path.starts_with(DIR)
        || path.split('/').any(|x| {
            matches!(x, "" | "." | ".." | ".git")
                || x.len() > 180
                || !x
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        })
    {
        return Err((27, 0));
    }
    Ok(())
}

fn safe(path: &str) -> R<()> {
    for (i, part) in Path::new(path).ancestors().enumerate() {
        if part.as_os_str().is_empty() {
            continue;
        }
        match fs::symlink_metadata(part) {
            Ok(meta) if (i == 0 && meta.is_file()) || (i > 0 && meta.is_dir()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            _ => return Err((11, i)),
        }
    }
    Ok(())
}
fn read(path: &str) -> R<Bytes> {
    safe(path)?;
    match fs::File::open(path) {
        Ok(file) => {
            let mut bytes = Vec::new();
            file.take(2 * MAX as u64 + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| (11, 0))?;
            if bytes.len() > 2 * MAX {
                return Err((4, 0));
            }
            Ok(Some(bytes))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err((11, 0)),
    }
}

fn replace(path: &str, expected: Option<&[u8]>, output: Option<&[u8]>) -> R<()> {
    if read(path)?.as_deref() != expected {
        return Err((31, 1));
    }
    if expected == output {
        return Ok(());
    }
    let Some(bytes) = output else {
        return fs::remove_file(path).map_err(|_| (11, 0));
    };
    if let Some(parent) = Path::new(path).parent() {
        fs::create_dir_all(parent).map_err(|_| (11, 2))?;
    }
    let temp = format!("{path}.{}.tmp", std::process::id());
    let mut f = fs::File::create_new(&temp).map_err(|_| (11, 3))?;
    let result = f.write_all(bytes).and_then(|_| fs::rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result.map_err(|_| (11, 4))
}

fn source(path: &str) -> String {
    format!("{DIR}{path}.z")
}
fn original(path: &str) -> R<Bytes> {
    validate(path)?;
    let ls = paths(&["ls-tree", "-z", "--name-only", BASE, "--", path])?;
    if ls.is_empty() {
        return Ok(None);
    }
    let raw = command(&["cat-file", "blob", &format!("{BASE}:{path}")])?;
    if raw.len() > MAX {
        return Err((4, 0));
    }
    Ok(Some(raw))
}

struct FilePlan<'a> {
    name: &'a str,
    base: Bytes,
    code: Bytes,
    actual: Bytes,
    expected: Bytes,
    edge: Value,
}

impl<'a> FilePlan<'a> {
    fn load(name: &'a str) -> R<Self> {
        let base = original(name)?;
        let code = read(&source(name))?;
        let (expected, edge) = if let Some(code) = &code {
            replay(name, base.as_deref(), code)?
        } else {
            (
                base.clone(),
                json!([
                    name,
                    null,
                    reads(name, base.as_deref()),
                    0,
                    base.as_deref().map(pin)
                ]),
            )
        };
        let actual = read(name)?;
        Ok(Self {
            name,
            base,
            code,
            actual,
            expected,
            edge,
        })
    }
    fn require(&self) -> R<()> {
        if self.actual != self.expected {
            return Err((31, usize::from(self.code.is_some())));
        }
        Ok(())
    }
    fn apply(&self, next: Option<&Value>, order: super::Order) -> R<Value> {
        self.require()?;
        let (code, out) = compile(self.name, self.base.as_deref(), next, order)?;
        let (new_code, edge) = if out == self.base {
            (
                None,
                json!([
                    self.name,
                    null,
                    reads(self.name, self.base.as_deref()),
                    0,
                    self.base.as_deref().map(pin)
                ]),
            )
        } else {
            let (replayed, edge) = replay(self.name, self.base.as_deref(), &code)?;
            if replayed != out {
                return Err((31, 2));
            }
            (Some(code), edge)
        };
        let dest = source(self.name);
        replace(&dest, self.code.as_deref(), new_code.as_deref())?;
        if let Err(e) = replace(self.name, self.actual.as_deref(), out.as_deref()) {
            replace(&dest, new_code.as_deref(), self.code.as_deref())?;
            return Err(e);
        }
        Ok(edge)
    }
}

include!("store/pointer.rs");
fn action(plan: &FilePlan<'_>, op: &str, args: &[String], stdin: impl Read) -> R<Value> {
    let path = plan.name;
    if op == "view" && args.len() <= 1 {
        plan.require()?;
        let raw = plan.actual.as_deref().ok_or((25, 0))?;
        let (v, mapped) = semantic(path, raw)?;
        let selection = args.first().map(String::as_str).unwrap_or("");
        return Ok(json!([
            path,
            pin(raw),
            mapped,
            selection,
            v.pointer(selection).ok_or((25, 0))?
        ]));
    }
    if path == LIST && matches!(op, "emit" | "rows" | "format" | "set" | "del") {
        return Err((36, 0));
    }
    if op == "need" && args.is_empty() {
        return Ok(
            json!({"target":path,"source":source(path),"requires":plan.edge[2],
            "verified":plan.actual==plan.expected,"current":plan.actual.as_deref().map(pin),
            "expected":plan.edge[4],"next":if plan.actual!=plan.expected {json!([20,"diff",path])}
                else if plan.actual.is_none(){json!([20,"set",path,"","object"])}
                else{json!([20,"check",path])}}),
        );
    }
    if op == "diff" && args.is_empty() {
        let a = plan
            .expected
            .as_deref()
            .map(|b| semantic(path, b))
            .transpose()?;
        let b = plan
            .actual
            .as_deref()
            .map(|b| semantic(path, b))
            .transpose()?;
        return Ok(json!([
            plan.expected == plan.actual,
            super::delta(a.as_ref().map(|x| &x.0), b.as_ref().map(|x| &x.0))?
        ]));
    }
    if op == "restore" && args.is_empty() {
        if plan.actual.is_some() {
            return Err((31, 1));
        }
        replace(path, None, plan.expected.as_deref())?;
        return Ok(plan.edge.clone());
    }
    plan.require()?;
    match (op, args) {
        ("check", []) => Ok(plan.edge.clone()),
        ("steps", []) => {
            if let Some(raw) = &plan.code {
                let p: Program = rmp_serde::from_slice(raw).map_err(|_| (13, 0))?;
                Ok(Value::Array(p.4))
            } else {
                Ok(json!([]))
            }
        }
        ("emit" | "rows", []) => {
            let mut bytes = vec![];
            stdin
                .take(MAX as u64 + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| (11, 0))?;
            let tree = layout::parse(&bytes)?;
            plan.apply(Some(&tree.data), (op == "rows").then_some(tree.order))
        }
        ("format", []) => {
            let doc = layout::parse(plan.actual.as_deref().ok_or((25, 0))?)?;
            plan.apply(Some(&doc.data), None)
        }
        ("set", [p, _, ..]) | ("del", [p]) => {
            let mut doc = plan
                .actual
                .as_deref()
                .map(layout::parse)
                .transpose()?
                .map(|t| t.data);
            let parts = pointer(doc.as_ref().unwrap_or(&Value::Null), p)?;
            let row = if op == "set" {
                json!(["set", parts, value(&args[1], &args[2..])?])
            } else {
                json!(["del", parts])
            };
            edit(&mut doc, &row)?;
            plan.apply(doc.as_ref(), None)
        }
        _ => Err((27, 0)),
    }
}
fn check(out: &mut impl Write) -> R<()> {
    let mut edges = vec![];
    let mut faults = vec![];
    for path in targets()? {
        validate(&path)?;
        let program = source(&path);
        safe(&program)?;
        if !Path::new(&program).try_exists().map_err(|_| (11, 0))? {
            faults.push(json!([path, [31, 0], [20, "need", path]]));
            continue;
        }
        match FilePlan::load(&path).and_then(|p| {
            p.require()?;
            Ok(p.edge)
        }) {
            Ok(edge) => edges.push(edge),
            Err(e) => faults.push(json!([path, e, [20, "need", path]])),
        }
    }
    let ok = faults.is_empty();
    writeln!(
        out,
        "{}",
        json!({"v":1,"base":BASE,"ok":ok,"edges":edges,"faults":faults})
    )
    .map_err(|_| (11, 0))?;
    if !ok {
        return Err((31, faults.len()));
    }
    Ok(())
}
include!("store/inputs.rs");
pub fn run(args: &[String], stdin: impl Read, out: &mut impl Write) -> R<()> {
    let result = match args {
        [] => super::schema(),
        [op] if op == "base" => json!(BASE),
        [op] if op == "render" => {
            let mut bytes = Vec::new();
            stdin
                .take(MAX as u64 + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| (11, 0))?;
            let doc = layout::parse(&bytes)?;
            return out
                .write_all(&super::render(&doc.data)?)
                .map_err(|_| (11, 0));
        }
        [op, a, b] if op == "diff" => {
            validate(a)?;
            validate(b)?;
            let parse = |path: &str| semantic(path, &read(path)?.ok_or((11, 0))?);
            let left = parse(a)?;
            let right = parse(b)?;
            json!(super::diff(&left.0, &right.0)?)
        }
        _ => {
            if command(&["rev-parse", "--show-prefix"])?.as_slice() != b"\n" {
                return Err((11, 0));
            }
            match args {
                [op] if op == "check" => return check(out),
                [op] if op == "scan" => scan()?,
                [op] if op == "audit" => return audit(out, "compiler", None),
                [op, scope] if op == "audit" => return audit(out, scope, None),
                [op, hash] if op == "bind" => return audit(out, "compiler", Some(hash)),
                [op, path, rest @ ..] => action(&FilePlan::load(path)?, op, rest, stdin)?,
                _ => return Err((27, 0)),
            }
        }
    };
    writeln!(out, "{result}").map_err(|_| (11, 0))
}
