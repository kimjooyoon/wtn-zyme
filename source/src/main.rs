mod adapters;
mod advance;
mod change;
#[path = "../../ci/route/push.rs"]
mod push;
use wtn_zyme::span;
mod custody;
mod gate;
mod git;
mod inventory;
mod mcp_release;
mod native;
mod obligations;
mod order;
mod partition;
mod plan;
mod probes;
mod query;
mod record;
mod registry;
mod relations;
mod replay;
mod report;
#[path = "../../src/rpc.rs"]
mod rpc;
#[path = "../../src/mcp_session.rs"]
mod session;
mod syntax;
#[cfg(test)]
mod tests;
mod tool;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    io::Write,
    path::{Path, PathBuf},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Edge = (String, String, String);
type Hits = BTreeMap<String, BTreeSet<(String, usize, usize)>>;
const LIMIT: usize = 400;

fn hash(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

#[derive(Default)]
struct Data {
    files: BTreeSet<String>,
    nodes: BTreeSet<String>,
    edges: BTreeSet<Edge>,
    faults: BTreeSet<Edge>,
    unresolved: BTreeSet<Edge>,
    defs: Hits,
    dupes: Hits,
    registry: registry::Tools,
}

struct Review {
    source: String,
    digest: String,
}

#[derive(Default)]
struct Graph {
    repos: BTreeMap<String, String>,
    files: BTreeMap<String, git::File>,
    data: Data,
    changed: BTreeSet<String>,
    baseline: BTreeMap<String, usize>,
    push: Option<Value>,
    epoch: String,
    inventory: inventory::Inventory,
    report: Option<Value>,
    ledger: Option<Value>,
    review: Option<Review>,
    paired: native::duel::columns::samples::Index,
    trials: BTreeMap<String, Value>,
    comparison: Option<Value>,
    replica: Option<Box<advance::repeat::Index>>,
}

impl Graph {
    fn build(roots: &[PathBuf], mode: &str) -> Result<Self> {
        let mut g = Self::default();
        for dir in roots {
            git::load(&mut g, dir, mode == "1", "HEAD")?;
        }
        g.connect()?;
        let mut h = Sha256::new();
        for (path, f) in &g.files {
            h.update(path.as_bytes());
            h.update([0]);
            h.update(&f.id);
        }
        h.update(serde_json::to_vec(&g.repos)?);
        g.epoch = hex::encode(h.finalize());
        Ok(g)
    }

    fn compare(&mut self, root: &Path, rev: &str) -> Result<()> {
        let mut old = Self::default();
        git::load(&mut old, root, false, rev)?;
        let prefix = format!("{}/", git::name(root)?);
        for p in self
            .files
            .keys()
            .chain(old.files.keys())
            .filter(|p| p.starts_with(&prefix))
        {
            let before = old.files.get(p);
            let after = self.files.get(p);
            if before.map(|f| &f.id) == after.map(|f| &f.id) {
                continue;
            }
            self.changed.insert(p.clone());
            let prev = before.map_or(0, |f| f.lines);
            self.baseline.insert(p.clone(), prev);
            if let Some(f) = after
                && git::code(p)
                && f.lines > LIMIT.max(prev)
            {
                self.data.fault(p, "limit", &prev.max(LIMIT).to_string());
            }
        }
        Ok(())
    }

    fn report(&self) -> Value {
        let files: BTreeMap<_, _> = self
            .files
            .iter()
            .map(|(p, f)| (p, json!([f.lines, f.bytes, f.id])))
            .collect();
        let mut summary = BTreeMap::new();
        for (name, rev) in &self.repos {
            let mut rows = 0;
            let mut long = 0;
            let mut max = 0;
            let prefix = format!("{name}/");
            for (p, f) in &self.files {
                if p.starts_with(&prefix) && git::code(p) {
                    rows += 1;
                    long += usize::from(f.lines > LIMIT);
                    max = max.max(f.lines);
                }
            }
            summary.insert(name, json!([rev, rows, long, max]));
        }
        let mut out = json!({"v":1,"epoch":self.epoch,"limit":LIMIT,"repo":summary,"files":files,"before":self.baseline,
            "nodes":self.data.nodes,"edges":self.data.edges,"defines":self.data.defs,"copies":self.data.dupes,
            "hold":self.data.faults,"unresolved":self.data.unresolved,
            "review":self.impact(&self.changed),"ok":self.data.faults.is_empty()});
        if let Some(push) = &self.push {
            out["push"] = push.clone();
        }
        out
    }
}

fn run() -> Result<bool> {
    let mut args = env::args().skip(1);
    let mode = args.next().ok_or("mode")?;
    if mode == "17" {
        let options = args.collect::<Vec<_>>();
        match options.as_slice() {
            [] => return mcp_release::managed(None),
            [op, rest @ ..] if op == "88" => return custody::run(rest),
            [op] if op == "87" => {
                println!("{}", mcp_release::policy());
                return Ok(true);
            }
            [op, pin, file] if op == "741" => return mcp_release::managed(Some((pin, file))),
            _ => {}
        }
        return replay_mode(&mode, options.into_iter());
    }
    if mode == "12" {
        return advance::entry(&args.collect::<Vec<_>>());
    }
    if mode == "13" {
        return native::entry(&args.collect::<Vec<_>>());
    }
    if mode == "11" {
        let source = args.next().ok_or("path")?;
        let digest = args.next().ok_or("digest")?;
        if args.next().is_some() {
            return Err("args".into());
        }
        let graph = replay::load(Path::new(&source), &digest)?;
        let summary = plan::fixtures::execute(&graph)?;
        println!("{summary}");
        return Ok(true);
    }
    if mode == "7" || mode == "9" {
        return plan::run(&mode, args);
    }
    if mode == "8" || mode == "10" {
        gate::entry(&args.collect::<Vec<_>>(), mode == "10")?;
        return Ok(true);
    }
    if mode == "6" {
        if args.next().is_some() {
            return Err("args".into());
        }
        order::emit()?;
        return Ok(true);
    }
    if mode == "4" {
        partition::emit()?;
        return Ok(true);
    }
    if mode == "5" {
        return replay_mode(&mode, args);
    }
    build_mode(&mode, args)
}

fn replay_mode(mode: &str, mut args: impl Iterator<Item = String>) -> Result<bool> {
    let path = args.next().ok_or("path")?;
    let pin = args.next().ok_or("digest")?;
    let mut graph = replay::load(Path::new(&path), &pin)?;
    if graph.data.nodes.contains("plan/10") && !graph.data.nodes.contains(&plan::catalog().anchor) {
        return Err("contract_mismatch".into());
    }
    if let Some(dir) = args.next() {
        let digest = args.next().ok_or("gate_digest")?;
        let report = args.next();
        gate::attach(&mut graph, &path, &dir, &digest, report.as_deref())?;
        if let Some(other) = args.next() {
            let pin = args.next().ok_or("replica_digest")?;
            if args.next().is_some() {
                return Err("args".into());
            }
            advance::repeat::attach(&mut graph, &other, &pin)?;
        }
    }
    if mode == "17" {
        tool::serve(graph)
    } else {
        serve(&graph)
    }
}

fn build_mode(mode: &str, args: impl Iterator<Item = String>) -> Result<bool> {
    let mut roots = args.map(PathBuf::from).collect::<Vec<_>>();
    if roots.is_empty() {
        roots.push(PathBuf::from("."));
    }
    if !matches!(mode, "0" | "1" | "2" | "3") {
        return Err("mode".into());
    }
    let mut g = Graph::build(&roots, mode)?;
    if mode == "1" || mode == "2" {
        for root in roots.iter().take(if mode == "1" { roots.len() } else { 1 }) {
            if mode == "1" {
                g.compare(root, "HEAD")?;
            } else {
                g.compare_push(root, change::before(root)?.as_deref())?;
            }
        }
    }
    if mode == "2" || mode == "3" {
        println!("{}", g.report());
        return Ok(g.data.faults.is_empty());
    }
    serve(&g)
}

fn serve(g: &Graph) -> Result<bool> {
    serve_bound(g, None)
}

fn serve_bound(g: &Graph, bound: Option<&advance::repeat::execute::Bound<'_>>) -> Result<bool> {
    let mut stdout = std::io::stdout().lock();
    let mut input = std::io::stdin().lock();
    while let Some(line) = query::line(&mut input)? {
        let v = serde_json::from_slice(&line).ok();
        let answer = v
            .and_then(|v| g.ask_bound(&v, bound))
            .unwrap_or_else(|| json!([-1, 27]));
        writeln!(stdout, "{answer}")?;
    }
    Ok(true)
}

fn main() {
    match run() {
        Ok(true) => (),
        Ok(false) => std::process::exit(1),
        Err(e) => {
            eprintln!("{}", json!([-1, 31, e.to_string()]));
            std::process::exit(2)
        }
    }
}
