use super::{BASE, Bytes, MAX, Program, R, Value, compile, edit, json, layout, pin, reads, replay};
use std::{
    collections::BTreeSet,
    fs,
    io::{Read, Write},
    path::Path,
    process::Command,
};

const DIR: &str = "ci/inputs/";
fn semantic(name: &str, raw: &[u8]) -> R<(Value, bool)> {
    let sealed = match name {
        "ecosystem/equivalence/delivery.json" => {
            "294bfa055fd882d0835ff8ece53feba6ecaa9d7d4f8cbb01d5c587928557dd58"
        }
        "ecosystem/equivalence/then_pack.json" => {
            "976260f9d7b4102bd75cb7a67038052568ffc13c21b427b1631f6afc427257f3"
        }
        _ => "",
    };
    if !sealed.is_empty() && pin(raw) == sealed {
        let bytes = std::str::from_utf8(raw).map_err(|_| (13, 0))?;
        let view = bytes.replacen("\n\"bytes\":\"", "\n\"byte_encoding\":\"", 1);
        let result = layout::parse(view.as_bytes())?.data;
        if !result["byte_encoding"].is_string() || !result["bytes"].is_array() {
            return Err((31, 0));
        }
        return Ok((result, true));
    }
    Ok((layout::parse(raw)?.data, false))
}

fn scan() -> R<Value> {
    let files = paths(&["ls-files", "--cached", "-z"])?;
    let mut aliases = Vec::new();
    let mut nodes = Vec::new();
    for name in files
        .into_iter()
        .filter(|f| f.to_ascii_lowercase().ends_with(".json"))
        .collect::<BTreeSet<_>>()
    {
        validate(&name)?;
        let Some(raw) = read(&name)? else { continue };
        let (view, mapped) = semantic(&name, &raw)?;
        let raw_id = pin(&raw);
        if mapped {
            aliases.push(json!([
                name,
                raw_id,
                ["bytes", 0, "byte_encoding"],
                ["bytes", 1, "bytes"]
            ]));
        }
        nodes.push(json!([name, raw_id, crate::library::hash(&view)]));
    }
    Ok(
        json!({"v":1,"count":nodes.len(),"root":crate::library::hash(&Value::Array(nodes)),"aliases":aliases}),
    )
}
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

fn pointer(v: &Value, p: &str) -> R<Vec<Value>> {
    if p.is_empty() {
        return Ok(vec![]);
    }
    let mut path = vec![];
    let mut current = Some(v);
    for k in p.strip_prefix('/').ok_or((27, 1))?.split('/') {
        let key = k.replace("~1", "/").replace("~0", "~");
        if key.replace('~', "~0").replace('/', "~1") != k {
            return Err((27, 1));
        }
        if let Some(Value::Array(a)) = current {
            let i = if key == "-" {
                a.len()
            } else {
                key.parse::<usize>().map_err(|_| (27, 1))?
            };
            if key != "-" && key != i.to_string() {
                return Err((27, 1));
            }
            path.push(json!(i));
            current = a.get(i);
        } else {
            current = current.and_then(|v| v.get(&key));
            path.push(json!(key));
        }
    }
    Ok(path)
}

fn value(kind: &str, args: &[String]) -> R<Value> {
    match (kind, args) {
        ("null", []) => Ok(Value::Null),
        ("array", []) => Ok(json!([])),
        ("object", []) => Ok(json!({})),
        ("str", [s]) => Ok(json!(s)),
        ("u64", [s]) => s.parse::<u64>().map(Value::from).map_err(|_| (27, 0)),
        ("i64", [s]) => s.parse::<i64>().map(Value::from).map_err(|_| (27, 0)),
        ("bool", [s]) => s.parse::<bool>().map(Value::from).map_err(|_| (27, 0)),
        _ => Err((27, 2)),
    }
}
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
const LIST: &str = "ci/reads.json";
const TRIAL: &str = "ci/trial-reads.json";
const ENTRY: &str = "examples/wtn-zyme-trial.rs";
fn inputs(bin: &str, entry: &str) -> R<BTreeSet<String>> {
    let text =
        String::from_utf8(read(&format!("{bin}.d"))?.ok_or((11, 0))?).map_err(|_| (13, 0))?;
    let root = std::env::current_dir().map_err(|_| (11, 0))?;
    let (target, deps) = text.trim_end().split_once(": ").ok_or((13, 0))?;
    if Path::new(&target.replace("\\ ", " ")) != root.join(bin) {
        return Err((36, 0));
    }
    let mut set = BTreeSet::new();
    for field in deps.replace("\\ ", "\0").split_ascii_whitespace() {
        let name = field.replace('\0', " ");
        let rel = Path::new(&name)
            .strip_prefix(&root)
            .map_err(|_| (36, 0))?
            .to_str()
            .ok_or((13, 0))?;
        validate_input(rel)?;
        safe(rel)?;
        if !(rel == entry
            || rel.ends_with(".json")
            || rel.ends_with(".lean")
            || rel.starts_with("src/") && rel.ends_with(".rs"))
            || !Path::new(rel).is_file()
            || !set.insert(rel.to_owned())
        {
            return Err((36, set.len()));
        }
    }
    if !set.contains("src/lib.rs") || !set.contains(entry) {
        return Err((36, 0));
    }
    Ok(set)
}
fn trial_inputs(required: &mut BTreeSet<String>) -> R<String> {
    let policy = FilePlan::load(TRIAL)?;
    policy.require()?;
    let bytes = policy.actual.ok_or((11, 0))?;
    let doc = layout::parse(&bytes)?.data;
    if doc["entry"] != ENTRY
        || doc["source"] != LIST
        || doc.as_object().is_none_or(|map| map.len() != 3)
    {
        return Err((36, 0));
    }
    let mut last = "";
    for item in super::array(&doc["exclude"], 0)? {
        let path = item.as_str().ok_or((13, 0))?;
        if path <= last
            || !path.starts_with("src/")
            || !path.ends_with(".rs")
            || !required.remove(path)
        {
            return Err((36, 0));
        }
        last = path;
    }
    if required.contains("src/main.rs") || !required.insert(ENTRY.to_owned()) {
        return Err((36, 0));
    }
    Ok(pin(&bytes))
}
fn audit(out: &mut impl Write, scope: &str, bind: Option<&str>) -> R<()> {
    let plan = FilePlan::load(LIST)?;
    plan.require()?;
    let mut required: BTreeSet<String> = match &plan.actual {
        None => BTreeSet::new(),
        Some(buf) => {
            let names: BTreeSet<String> = serde_json::from_slice(buf).map_err(|_| (13, 0))?;
            if layout::parse(buf)?.data != json!(names) {
                return Err((36, 0));
            }
            names
        }
    };
    let (bin, entry) = match scope {
        "compiler" => ("target/debug/wtn-zyme", "src/main.rs"),
        "trial" => ("target/debug/examples/wtn-zyme-trial", ENTRY),
        "bundle" => ("target/trial-build/release/examples/wtn-zyme-trial", ENTRY),
        _ => return Err((27, 0)),
    };
    let actual = inputs(bin, entry)?;
    let projection = if entry == ENTRY {
        Some(trial_inputs(&mut required)?)
    } else {
        None
    };
    let hash = pin(&serde_json::to_vec(&actual).unwrap());
    if let Some(grant) = bind {
        if projection.is_some() || hash != grant {
            return Err((36, 0));
        }
        let edge = plan.apply(Some(&json!(actual)), None)?;
        return writeln!(out, "{edge}").map_err(|_| (11, 0));
    }
    let missing: Vec<_> = required.difference(&actual).collect();
    let extra: Vec<_> = actual.difference(&required).collect();
    let ok = required == actual;
    let next = if ok {
        json!([20, "check"])
    } else if projection.is_some() {
        json!([20, "view", TRIAL, "/exclude"])
    } else {
        json!([20, "bind", hash])
    };
    let mut report = json!({"ok":ok,"source":LIST,"count":actual.len(),"missing":missing,"extra":extra,"digest":hash,"next":next});
    if let Some(id) = projection {
        report["projection"] = json!([TRIAL, id, scope]);
    }
    writeln!(out, "{report}").map_err(|_| (11, 0))?;
    if !ok {
        return Err((36, missing.len() + extra.len()));
    }
    Ok(())
}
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
