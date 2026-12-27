use super::{Result, Value, check, hash, json};
use crate::native::{duel::launch, pipe};
use std::{
    collections::BTreeSet,
    fs,
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Command, Stdio},
};

const PATHS: [&str; 5] = [
    "src/mcp/claims.rs",
    "src/mcp/phases.rs",
    "src/mcp/earnings.rs",
    "src/mcp/delivery.rs",
    "tests/mcp/delivery_pages.rs",
];
const SYMBOLS: &[(usize, &str)] = &[
    (0, "indexed"),
    (0, "many"),
    (0, "literal"),
    (1, "window_order"),
    (2, "bundle_slots"),
    (2, "trim_watches"),
    (3, "encode"),
    (3, "decode"),
];

fn git(root: &Path, args: &[&str], input: &[u8]) -> Result<String> {
    let data = pipe::exchange(
        Command::new("git")
            .env_clear()
            .env("PATH", std::env::var_os("PATH").ok_or("lookup_env")?)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .current_dir(root)
            .args(["--no-replace-objects", "-c", "core.hooksPath=/dev/null"])
            .args(args),
        input,
        4096,
        "lookup_git",
    )
    .map_err(|e| format!("{e}/{}", args[0]))?;
    Ok(String::from_utf8(data)?.trim().to_owned())
}

fn exact(rows: &Value, name: &str, loc: &str) -> Result<()> {
    let mut matches = rows["answer"]
        .as_array()
        .ok_or("lookup_hits")?
        .iter()
        .filter(|r| r[1] == name);
    check(
        matches.next().is_some_and(|row| row[0] == loc) && matches.next().is_none(),
        "lookup_ambiguous",
    )
}

fn symbols(root: &Path, ask: &mut impl FnMut(&str) -> Result<Value>) -> Result<Vec<Value>> {
    let mut out = Vec::new();
    for (index, &path) in PATHS.iter().enumerate().take(4) {
        let module = path
            .strip_prefix("src/mcp/")
            .and_then(|s| s.strip_suffix(".rs"))
            .ok_or("lookup_module")?;
        let source = fs::read_to_string(root.join(path))?;
        let ast = syn::parse_file(&source)?;
        for &(_, symbol) in SYMBOLS.iter().filter(|(i, _)| *i == index) {
            let mut items = ast.items.iter().filter_map(|item| match item {
                syn::Item::Fn(f) if f.sig.ident == symbol => Some(f),
                _ => None,
            });
            let f = items.next().ok_or("lookup_symbol")?;
            check(items.next().is_none(), "lookup_multiple")?;
            let lo = f.sig.fn_token.span.start().line;
            let hi = f.block.brace_token.span.close().end().line;
            let name = format!("mcp::{module}::{symbol}");
            let loc = format!("wtn/{path}:{lo}");
            let answer = ask(&format!("find {name}"))?;
            exact(&answer, &name, &loc).map_err(|e| format!("{e}/{name}"))?;
            out.push(json!([name, index + 1, lo, hi + 1, f.sig.inputs.len()]));
        }
    }
    let missing = "zymegaxqjv";
    check(
        ask(&format!("find {missing}"))? == json!({"error":"nothing_found","words":[missing]}),
        "lookup_miss",
    )?;
    Ok(out)
}

fn anchors(graph: &Value) -> Result<Vec<Value>> {
    check(graph["repo"] == "wtn", "lookup_repo")?;
    let mut rows = vec![];
    for node in graph["nodes"].as_array().ok_or("lookup_nodes")? {
        let mut mask = 0usize;
        for key in ["src", "test"] {
            for a in node[key].as_array().into_iter().flatten() {
                let file = a
                    .as_str()
                    .ok_or("lookup_anchor")?
                    .split('#')
                    .next()
                    .unwrap();
                if let Some(i) = PATHS.iter().position(|s| *s == file) {
                    mask |= 1 << i;
                }
            }
        }
        if mask != 0 {
            let id = node["id"].as_str().ok_or("lookup_node")?;
            let effect = match node["op"].as_str() {
                Some("mcp.read") => 1,
                Some("mcp.write") => 2,
                _ => 4,
            };
            rows.push(json!([format!("wtn/{id}"), mask, effect]));
        }
    }
    Ok(rows)
}

fn impact(
    root: &Path,
    rows: &[Value],
    ask: &mut impl FnMut(&str) -> Result<Value>,
) -> Result<Vec<Vec<usize>>> {
    let mut edits = vec![];
    for &file in &PATHS {
        let mut bytes = fs::read(root.join(file))?;
        let original = git(root, &["rev-parse", &format!("HEAD:{file}")], b"")?;
        bytes.push(b'\n');
        let changed = git(root, &["hash-object", "-w", "--stdin"], &bytes)?;
        check(original != changed, "lookup_same")?;
        edits.push([original, changed]);
    }
    let count = 1 << PATHS.len();
    let mut masks = vec![Vec::new(); count];
    let mut prev = 0usize;
    for i in 0..=count {
        let mask = (i % count) ^ ((i % count) >> 1);
        if i != 0 {
            let bit = (prev ^ mask).trailing_zeros() as usize;
            let staged = &edits[bit][(mask >> bit) & 1];
            git(
                root,
                &["update-index", "--cacheinfo", "100644", staged, PATHS[bit]],
                b"",
            )?;
        }
        prev = mask;
        let reply = ask("checks")?;
        let plan = &reply["answer"];
        let files: BTreeSet<_> = PATHS
            .iter()
            .enumerate()
            .filter(|(i, _)| mask & (1 << i) != 0)
            .map(|(_, p)| format!("wtn/{p}"))
            .collect();
        check(plan["files"] == json!(files), "lookup_files")?;
        let mut wanted = vec![];
        let mut ids = vec![];
        for (k, node) in rows.iter().enumerate() {
            if node[1].as_u64().ok_or("lookup_touch")? & (mask as u64) != 0 {
                wanted.push(&node[0]);
                ids.push(100 + k);
            }
        }
        let empty = json!([]);
        let observed = plan.get("graph_ids").unwrap_or(&empty);
        check(
            *observed == json!(wanted) && (!wanted.is_empty() || mask == 0),
            "lookup_affected",
        )?;
        masks[mask] = ids;
    }
    check(
        git(root, &["status", "--porcelain"], b"")?.is_empty(),
        "lookup_restore",
    )?;
    Ok(masks)
}

fn run(
    root: &Path,
    pins: &Value,
    ask: &mut impl FnMut(&str) -> Result<Value>,
) -> Result<(Value, Value)> {
    let source = fs::read(root.join("spec/graph.json"))?;
    let rows = anchors(&serde_json::from_slice(&source)?)?;
    let names = symbols(root, ask)?;
    let sets = impact(root, &rows, ask)?;
    let phases = ask("phases")?;
    check(
        phases["answer"]["answers"] == SYMBOLS.len() + sets.len() + 2,
        "lookup_count",
    )?;
    Ok((
        json!({"pins":pins,"paths":PATHS,"nodes":rows,"symbols":names,"graph":hash(&source),"affected":sets,
        "miss":"zymegaxqjv","scope":"find_exact_and_checks_staged_path_candidates","queries":phases["answer"]["answers"]}),
        phases["answer"].clone(),
    ))
}

pub(in crate::native) fn collect(cached: bool) -> Result<Value> {
    let pins = crate::record::record(include_bytes!("../../../../../../ci/source.json"))?;
    let pin = |name: &str| {
        pins.as_array()
            .and_then(|rows| rows.iter().find(|r| r[0] == name))
            .and_then(|r| r[2].as_str())
            .ok_or("lookup_pin")
    };
    let wt = pin("wtn")?;
    let dir = launch::fresh(b"")?;
    let root = dir.0.join("wtn");
    let source = std::env::var("ZYME_WTN_GIT")?;
    let path = Path::new(&source).canonicalize()?;
    check(
        path.join(".git").is_dir() && git(&path, &["rev-parse", "HEAD"], b"")? == wt,
        "lookup_checkout",
    )?;
    git(
        &dir.0,
        &[
            "clone",
            "-q",
            "--no-checkout",
            "--no-hardlinks",
            "--",
            path.to_str().ok_or("lookup_path")?,
            "wtn",
        ],
        b"",
    )?;
    git(&root, &["checkout", "-q", "--detach", wt], b"")?;
    check(
        git(&root, &["rev-parse", "HEAD"], b"")? == wt,
        "lookup_revision",
    )?;
    let pins = json!([pin("formal")?, wt]);
    let store = cached
        .then(|| super::cache::Cache::start(&root, &pins))
        .transpose()?;
    let bin = super::super::super::path("ZYME_FORMAL")?;
    let mut cmd = Command::new(bin);
    cmd.current_dir(&root).env_clear();
    for key in ["PATH", "CARGO_HOME", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN"] {
        if let Some(value) = std::env::var_os(key) {
            cmd.env(key, value);
        }
    }
    for (key, default) in [("CARGO_HOME", ".cargo"), ("RUSTUP_HOME", ".rustup")] {
        if std::env::var_os(key).is_none() {
            let home = std::env::var_os("HOME").ok_or("lookup_home")?;
            cmd.env(key, Path::new(&home).join(default));
        }
    }
    let mut child = cmd
        .args(["query", "-"])
        .env("FORMAL_ROOT", &root)
        .env("XDG_CACHE_HOME", dir.0.join("cache"))
        .env("HOME", &dir.0)
        .env("CARGO_NET_OFFLINE", "true")
        .env("CARGO_BUILD_JOBS", "1")
        .env("RAYON_NUM_THREADS", "2")
        .env("CARGO_TARGET_DIR", dir.0.join("build"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().ok_or("lookup_input")?;
    let mut reply = BufReader::new(child.stdout.take().ok_or("lookup_output")?);
    let result = run(&root, &pins, &mut |request| {
        writeln!(&mut input, "{request}")?;
        let mut line = vec![];
        (&mut reply).take(256 << 10).read_until(b'\n', &mut line)?;
        check(line.last() == Some(&b'\n'), "lookup_line")?;
        let data: Value = serde_json::from_slice(&line)?;
        if let Some(reason) = data["error"].as_str()
            && reason != "nothing_found"
        {
            return Err(format!("lookup/{reason}/{}", data["program"]).into());
        }
        Ok(data)
    });
    drop(input);
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    let (answer, phases) = result?;
    check(
        status.success() && reply.fill_buf()?.is_empty(),
        "lookup_exit",
    )?;
    match store {
        Some(c) => c.finish(&root, &answer, &phases),
        None => Ok(answer),
    }
}

pub(in crate::native) fn probe(path: &str) -> Result<Value> {
    let data = crate::record::record(&crate::gate::read(path, 8192)?)?;
    let [reply, record] = data.as_array().ok_or("index_probe")?.as_slice() else {
        return Err("index_probe".into());
    };
    super::checked_source(&serde_json::to_vec(reply)?)?;
    let result = super::cache::verify(record)?;
    Ok(json!(result[2]["reused"] == false))
}

#[test]
fn fuzzy_hits_cannot_replace_one_exact_name_at_the_pinned_origin() {
    let hits = json!({"answer":[["wrong","name2"],["right","name"]]});
    assert!(exact(&hits, "name", "right").is_ok());
    for rows in [
        json!([]),
        json!([["wrong", "name"]]),
        json!([["right", "name"], ["other", "name"]]),
    ] {
        assert!(exact(&json!({"answer":rows}), "name", "right").is_err());
    }
}
