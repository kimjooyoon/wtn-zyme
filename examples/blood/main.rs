use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    env, fs,
    io::{self, Read, Write},
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

mod catalog;
mod edits;
mod evidence;
mod live;
mod ordered;
mod price;
mod selection;
mod snapshot;
#[cfg(test)]
mod tests;
use catalog::{Catalog, name, source};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const KERNEL: &str = wtn_zyme::BLOOD_LEAN_REVISION;

fn digest(path: &Path) -> Result<String> {
    let mut h = Sha256::new();
    let mut buf = [0u8; 32768];
    let mut src = fs::File::open(path)?;
    loop {
        let n = src.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

fn run(cmd: &mut Command, label: &str) -> Result<()> {
    if !cmd.stdin(Stdio::null()).status()?.success() {
        return Err(format!("failed {label}").into());
    }
    Ok(())
}

fn object(dir: &Path, k: &str) -> PathBuf {
    dir.join("objects").join(k).with_extension("olean")
}

fn view(dir: &Path, order: &[String], key: &str) -> Result<PathBuf> {
    let p = dir.join("imports").join(key);
    fs::create_dir_all(p.parent().unwrap())?;
    fs::create_dir(&p)?;
    for k in order {
        let target = p.join(format!("{}.olean", name(k)));
        if target.is_symlink() {
            return Err(format!("ambiguous {k}").into());
        }
        symlink(object(dir, k), target)?;
    }
    Ok(p)
}

fn roots(report: &Value) -> Result<Vec<&str>> {
    let mut set = BTreeSet::new();
    let mut labels = Vec::new();
    let modules = report["modules"].as_array().ok_or("modules")?;
    for pair in report["roots"].as_array().ok_or("roots")? {
        let [owner, label] = pair.as_array().ok_or("pair")?.as_slice() else {
            return Err("pair".into());
        };
        let s = label.as_str().ok_or("name")?;
        if s.is_empty() || s.len() > 256 || !modules.contains(owner) || !set.insert(s) {
            return Err("identity".into());
        }
        labels.push(s);
    }
    if labels.is_empty() {
        return Err("empty".into());
    }
    Ok(labels)
}

fn accept(report: &Value, reply: &Value) -> Result<()> {
    let expected = roots(report)?;
    if reply["v"] != 1
        || reply["engine"] != "kernel"
        || reply["status"] != "verified"
        || report["declarations"]
            .as_u64()
            .is_none_or(|n| n < expected.len() as u64)
        || reply["checked"] != report["declarations"]
        || reply["roots"] != json!(expected)
        || reply.get("axioms").is_some_and(|a| {
            a.as_array().is_none_or(|arr| {
                arr.iter().any(|s| {
                    !matches!(
                        s.as_str(),
                        Some("propext" | "Quot.sound" | "Classical.choice")
                    )
                })
            })
        })
    {
        return Err("kernel_contract".into());
    }
    Ok(())
}

fn kernel(bin: &Path, packet: &Path, report: &Value) -> Result<()> {
    let result = Command::new(bin)
        .arg("replay")
        .arg(packet)
        .args(roots(report)?)
        .stdin(Stdio::null())
        .output()?;
    let reply: Value = serde_json::from_slice(&result.stdout)?;
    if !result.status.success() {
        eprintln!(
            "{}",
            json!({"status":reply["status"],"code":reply["code"],
            "detail":reply["detail"].as_str().unwrap_or("").chars().take(120).collect::<String>()})
        );
        return Err("replay".into());
    }
    accept(report, &reply)
}

struct Build<'a> {
    base: &'a Path,
    graph: &'a Catalog,
    done: BTreeSet<String>,
}

impl<'a> Build<'a> {
    fn new(base: &'a Path, graph: &'a Catalog) -> Result<Self> {
        fs::create_dir(base.join("objects"))?;
        fs::create_dir(base.join("imports"))?;
        Ok(Self {
            base,
            graph,
            done: BTreeSet::new(),
        })
    }

    fn compile(&mut self, key: &str) -> Result<()> {
        if self.done.contains(key) {
            return Ok(());
        }
        let deps = self.graph.order(&self.graph.imports[key])?;
        let imports = view(self.base, &deps, key)?;
        let src = source(self.base, key);
        let out = object(self.base, key);
        fs::create_dir_all(out.parent().unwrap())?;
        run(
            Command::new("lean")
                .env("LEAN_PATH", imports)
                .args(["-j1", "-DwarningAsError=true", "-R"])
                .arg(src.parent().unwrap())
                .arg("-o")
                .arg(&out)
                .arg(&src)
                .stdout(Stdio::from(io::stderr())),
            key,
        )?;
        self.done.insert(key.into());
        Ok(())
    }

    fn check(&mut self, scope: &str, output: &Path) -> Result<Value> {
        let group = self.graph.groups.get(scope).ok_or("scope")?;
        let modules = group.iter().map(|s| name(s)).collect::<Vec<_>>();
        let closure = self.graph.order(group)?;
        let mut sources = Vec::new();
        for key in &closure {
            let path = source(self.base, key);
            let sha = digest(&path)?;
            self.compile(key)?;
            sources.push(json!([key, sha]));
        }
        let mut wants = modules.clone();
        wants.sort();
        wants.dedup();
        if wants.len() != modules.len() {
            return Err("modules".into());
        }
        let imports = view(self.base, &closure, &format!("_kernel/{scope}"))?;
        let path = output.join(scope);
        fs::create_dir(&path)?;
        let packet = path.join("proof.ndjson");
        let index = path.join("index.json");
        run(
            Command::new(self.base.join("roots"))
                .env("LEAN_PATH", imports)
                .arg(&index)
                .args(&modules)
                .stdout(fs::File::create_new(&packet)?),
            scope,
        )?;
        let mut r: Value = serde_json::from_slice(&fs::read(&index)?)?;
        if r["modules"] != json!(modules) {
            return Err("module_set".into());
        }
        r["scope"] = json!(scope);
        r["kernel"] = json!(KERNEL);
        r["sources"] = json!(sources);
        r["packet"] = json!(digest(&packet)?);
        r["v"] = json!(1);
        kernel(&self.base.join("blood-lean"), &packet, &r)?;
        for item in &sources {
            if item[1] != digest(&source(self.base, item[0].as_str().ok_or("source")?))? {
                return Err("source_changed".into());
            }
        }
        fs::write(&index, serde_json::to_vec(&r)?)?;
        Ok(json!([
            scope,
            group.len(),
            roots(&r)?.len(),
            r["declarations"],
            digest(&index)?
        ]))
    }
}

fn check(base: &Path, scope: &str, out: &Path) -> Result<Value> {
    let graph = Catalog::load(Some(base))?;
    let mut build = Build::new(base, &graph)?;
    let groups = if scope == "all" {
        graph.groups.keys().map(String::as_str).collect()
    } else {
        vec![scope]
    };
    let mut rows = vec![];
    let mut coverage = vec![];
    for s in groups {
        let row = build.check(s, out).map_err(|e| format!("{s} {e}"))?;
        let index = evidence::index(&out.join(s), row[4].as_str().ok_or("index_pin")?)?;
        coverage.push((s.to_owned(), evidence::fingerprint(&index)?));
        eprintln!("{row}");
        rows.push(row);
    }
    evidence::check(&coverage, scope == "all", out)?;
    if scope == "all"
        && (build.done.len() != graph.imports.len()
            || !graph.groups.contains_key("wtn")
            || !graph.groups.contains_key("deals"))
    {
        return Err("incomplete".into());
    }
    let table = if scope == "all" {
        Some(snapshot::check(&graph, &rows, out)?)
    } else {
        snapshot::scoped(&graph, scope, &rows[0])?;
        None
    };
    Ok(
        json!({"v":1,"status":"verified","engine":"blood-lean","kernel":KERNEL,
        "table":table,"compiled":build.done.len(),"columns":["scope","modules","roots","declarations","sha256"],
        "rows":rows,"authority":[]}),
    )
}

fn replay(base: &Path, path: &Path, pin: &str) -> Result<Value> {
    let r = evidence::index(path, pin)?;
    let packet = path.join("proof.ndjson");
    if r["packet"] != digest(&packet)? {
        return Err("packet".into());
    }
    kernel(&base.join("blood-lean"), &packet, &r)?;
    Ok(
        json!({"v":1,"scope":r["scope"],"roots":roots(&r)?.len(),"declarations":r["declarations"],
        "status":"verified","engine":"blood-lean","sha256":pin,"current":null,"authority":[]}),
    )
}

fn dispatch() -> Result<Value> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [op, group] if op == "coverage" => live::coverage(group),
        [op, group, argv @ ..] if op == "witness" => live::run(group, argv),
        [op, group, dir, pool] if op == "units" => live::units(group, dir, pool),
        [op, mode] if op == "receipt" => ordered::receipts::run(
            &env::current_dir()?.join(env::var("ZYME_BLOOD_STAGE")?),
            mode,
        ),
        [op, mode, rest @ ..] if op == "ordered" => ordered::run(
            &env::current_dir()?.join(env::var("ZYME_BLOOD_STAGE")?),
            mode,
            rest,
        ),
        [op] if op == "price" => price::generate(&PathBuf::from(env::var("ZYME_BLOOD_STAGE")?)),
        [] => Ok(Catalog::pinned().graph()),
        [op] if op == "edits" => edits::run_edits(None),
        [op, out] if op == "edits" => edits::run_edits(Some(Path::new(out))),
        [op, args @ ..] if op == "query" => {
            let query = match args {
                [] => json!([]),
                [m] if m == "edits" => json!([m]),
                [m, paths @ .., n] if m == "impact" && paths.len() > 1 => {
                    json!([m, paths, n.parse::<usize>()?])
                }
                [m, k] if m == "show" || (m == "live" && k.parse::<usize>().is_err()) => {
                    json!([m, k])
                }
                [m, n] => json!([m, n.parse::<usize>()?]),
                [m, k, n] => json!([m, k, n.parse::<usize>()?]),
                _ => return Err("input".into()),
            };
            let row = wtn_zyme::Agent::preview_task(&json!("blood_lean"), &json!([query]))
                .map_err(|_| "query")?;
            Ok(row[0]["preview"].clone())
        }
        [op, path, pin, term, offset] if op == "roots" => {
            evidence::search(Path::new(path), pin, term, offset.parse()?)
        }
        [op, term, offset] if op == "find" => Catalog::pinned().find(term, offset.parse()?),
        [op, scope, out] if op == "verify" => check(
            &env::current_dir()?.join(env::var("ZYME_BLOOD_STAGE")?),
            scope,
            Path::new(out),
        ),
        [op, path, pin] if op == "replay" => replay(
            &env::current_dir()?.join(env::var("ZYME_BLOOD_STAGE")?),
            Path::new(path),
            pin,
        ),
        _ => Err("input".into()),
    }
}

fn main() {
    let (status, row) = match dispatch() {
        Ok(row) => (0, row),
        Err(e) => (
            2,
            json!({"v":1,"status":"hold","error":e.to_string().chars().take(240).collect::<String>(),"authority":[]}),
        ),
    };
    writeln!(io::stdout().lock(), "{row}").unwrap();
    if status != 0 {
        std::process::exit(status)
    }
}
