use crate::{Result, hash};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
mod tests;

type Files = BTreeMap<String, Vec<u8>>;

fn require(ok: bool, field: &'static str) -> Result<()> {
    if !ok {
        return Err(field.into());
    }
    Ok(())
}

fn bytes<'a>(files: &'a Files, path: &str) -> Result<&'a [u8]> {
    files
        .get(path)
        .map(Vec::as_slice)
        .filter(|b| !b.is_empty())
        .ok_or_else(|| format!("checkpoint_file {path}").into())
}

fn fields(value: &Value) -> usize {
    match value {
        Value::Object(map) => map.len() + map.values().map(fields).sum::<usize>(),
        Value::Array(items) => items.iter().map(fields).sum(),
        _ => 0,
    }
}

fn read(files: &Files, path: &str) -> Result<Value> {
    let raw = bytes(files, path)?;
    let value: Value = serde_json::from_slice(raw)?;
    let mut count = 0;
    let mut quoted = false;
    let mut iter = raw.iter();
    while let Some(&b) = iter.next() {
        match b {
            b'\\' if quoted => {
                let _ = iter.next();
            }
            b'"' => quoted = !quoted,
            b':' if !quoted => count += 1,
            _ => (),
        }
    }
    require(count == fields(&value), "checkpoint_duplicate_key")?;
    Ok(value)
}

fn digest(v: &Value) -> bool {
    v.as_str().is_some_and(|s| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    })
}

fn model(repo: &Files, name: &str) -> Result<String> {
    Ok(hash(bytes(repo, &format!("proof/ledger/{name}.smt2"))?))
}

fn restart(repo: &Files, cp: &Value) -> Result<()> {
    let mut expected = json!({
        "model":model(repo,"resume")?,"cuts":[0,1,1,2,0,0,3],"scopes":32,
        "retained":1,"dispatch":false,"promote":false
    });
    if cp["restart"].get("ops").is_some() {
        expected["ops"] = json!([860, 863]);
    }
    require(cp["restart"] == expected, "checkpoint_restart")?;
    let mut models = Vec::new();
    for name in ["octets", "recheck", "usage", "crash", "spans", "race"] {
        let sha = model(repo, name)?;
        if matches!(name, "crash" | "spans" | "race") {
            let proof = &cp["execution"][name];
            require(
                proof["model"] == sha
                    && proof["refinement"] == "unsat"
                    && (name == "spans" || proof["safety"] == "unsat"),
                "checkpoint_refinement",
            )?;
        }
        models.push(json!([format!("proof/ledger/{name}.smt2"), sha]));
    }
    require(cp["models"] == Value::Array(models), "checkpoint_models")
}

fn tasks(cp: &Value, graph: &Value, ids: &[String]) -> Result<usize> {
    let rows = cp["tasks"].as_array().ok_or("checkpoint_tasks")?;
    require(
        rows.len() == ids.len() && cp["linked"] == ids.len(),
        "checkpoint_linked",
    )?;
    let mut names = BTreeMap::new();
    let mut tests = BTreeMap::<_, BTreeSet<_>>::new();
    for edge in graph["edges"].as_array().ok_or("checkpoint_edges")? {
        let [id, kind, target] = edge.as_array().ok_or("checkpoint_edge")?.as_slice() else {
            return Err("checkpoint_edge".into());
        };
        let id = id.as_str().ok_or("checkpoint_id")?;
        let target = target.as_str().ok_or("checkpoint_target")?;
        match kind.as_str().ok_or("checkpoint_relation")? {
            "task_name" => {
                let name = target.strip_prefix("task/").ok_or("checkpoint_name")?;
                require(
                    !name.is_empty() && names.insert(id, name).is_none(),
                    "checkpoint_mapping",
                )?;
            }
            "checked_by"
                if target.starts_with("wtn-zyme/tests/") && !graph["files"][target].is_null() =>
            {
                require(
                    target.split('/').all(|s| !matches!(s, "" | "." | ".."))
                        && tests.entry(id).or_default().insert(target),
                    "checkpoint_test_path",
                )?;
            }
            _ => (),
        }
    }
    let mut seen = BTreeSet::new();
    let mut checks = BTreeSet::<&str>::new();
    for (id, row) in ids.iter().zip(rows) {
        let name = *names.get(id.as_str()).ok_or("checkpoint_unmapped")?;
        let paths = tests.get(id.as_str()).ok_or("checkpoint_untested")?;
        require(
            row.as_array().is_some_and(|a| a.len() == 4)
                && row[0] == id.as_str()
                && row[1] == name
                && seen.insert(name)
                && digest(&row[2])
                && row[3] == json!(paths),
            "checkpoint_task",
        )?;
        checks.extend(paths.iter().copied());
    }
    require(cp["checks"] == json!(checks), "checkpoint_checks")?;
    Ok(names.len())
}

fn execution(repo: &Files, cp: &Value, wtn: &str, count: usize) -> Result<()> {
    let e = &cp["execution"];
    let orig = &e["original"];
    let append = &orig["append"];
    let vectors = &e["vectors"];
    require(
        e == &read(repo, "ci/bulk.json")?
            && e["v"] == 3
            && e["race"]["schedules"].as_u64().is_some_and(|s| s >= 1024)
            && orig["source"] == wtn
            && orig["authority"] == "none"
            && orig["dispatch"] == false
            && append["source"] == wtn
            && append["retry"] == false
            && append["dispatch"] == false
            && append["promote"] == false,
        "checkpoint_bulk",
    )?;
    require(
        vectors["hashes"]["vectors"] == hash(bytes(repo, "ci/vectors.jsonl")?)
            && vectors["accepted"] == count
            && vectors["rejected"] == count
            && count > 0
            && vectors["dispatch"] == false
            && vectors["authority"] == "none",
        "checkpoint_vectors",
    )?;
    restart(repo, cp)
}

fn controls(files: &Files, repo: &Files, vectors: &Value) -> Result<()> {
    let bundle = read(files, "bundle-gate.json")?;
    let stream = read(files, "stream-gate.json")?;
    for (name, gate) in [("bundle", &bundle), ("stream", &stream)] {
        let spec = read(repo, &format!("ci/{name}.json"))?;
        require(
            spec["v"] == 1
                && spec["gate"] == *gate
                && gate["proof"]["model"] == model(repo, name)?
                && gate["proof"]["safety"] == "unsat"
                && gate["matrix"]["tasks"] == vectors["accepted"]
                && gate["matrix"]["dispatch"] == false
                && gate["matrix"]["retry"] == false,
            "checkpoint_control",
        )?;
    }
    require(
        bundle["matrix"]["vectors"] == vectors["hashes"]["vectors"]
            && stream["proof"]["eager"] == bundle["proof"]["model"]
            && stream["renew"]["measurements_reused"] == 0,
        "checkpoint_stream",
    )
}

fn resale(files: &Files, repo: &Files, wtn: &str) -> Result<()> {
    let observed = read(files, "resale.json")?;
    let proof = read(files, "resale-proof.json")?;
    let spec = read(repo, "ci/resale.json")?;
    require(
        spec == json!({"source":["wtn","wtn",wtn],"observed":observed,"proof":proof})
            && observed.as_array().is_some_and(|a| a.len() == 7)
            && observed[0] == 62
            && observed[1] == 17
            && observed[5] == "unverified"
            && observed[6] == false,
        "checkpoint_resale",
    )?;
    require(
        proof["model"] == model(repo, "Resale")?
            && proof["safety"] == "unsat"
            && proof["counterexamples"] == "sat"
            && proof["op"] == json!([62, 17])
            && proof["authority"] == json!([])
            && proof["retry"] == false
            && proof["dispatch"] == false
            && proof["promote"] == false,
        "checkpoint_resale_proof",
    )
}

fn fixtures(files: &Files, repo: &Files, gate: &Value) -> Result<()> {
    if !repo.contains_key("ci/fixtures.json") && !files.contains_key("fixtures.json") {
        return Ok(());
    }
    let suite = read(repo, "ci/fixtures.json")?;
    let receipt = read(files, "fixtures.json")?;
    let overlap = json!({"parallel_readers":256,"before":256,"pinned":256,
        "racing":256,"after_ack":256,"torn_snapshot":0});
    require(
        receipt == json!({"suite":suite,"overlap":overlap})
            && suite["v"] == 1
            && suite["kind"] == "synthetic"
            && suite["references"] == "required"
            && suite["promote"] == false
            && suite["dispatch"] == false
            && suite["retry"] == false
            && suite["authority"] == json!([])
            && digest(&suite["digest"]),
        "checkpoint_fixture",
    )?;
    let ranks = suite["by_rank"].as_array().ok_or("checkpoint_ranks")?;
    let targets = gate["targets"].as_u64().ok_or("checkpoint_targets")?;
    let mut seen = BTreeSet::new();
    let mut total = 0u64;
    for row in ranks {
        let rank = row[0].as_u64().ok_or("checkpoint_rank")?;
        let n = row[1].as_u64().ok_or("checkpoint_count")?;
        require(
            row.as_array().is_some_and(|a| a.len() == 2) && rank > 0 && n > 0 && seen.insert(rank),
            "checkpoint_rank",
        )?;
        total = total.checked_add(n).ok_or("checkpoint_overflow")?;
    }
    require(
        suite["cases"] == total
            && suite["ids"] == seen.len()
            && seen.len() as u64 >= targets.div_ceil(5),
        "checkpoint_coverage",
    )
}

pub(super) fn check(
    files: &BTreeMap<String, Vec<u8>>,
    repo: &BTreeMap<String, Vec<u8>>,
    graph: &Value,
    gate: &Value,
    ids: &[String],
) -> Result<()> {
    let cp = read(files, "checkpoint.json")?;
    let wtn = graph["repo"]["wtn"][0]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("checkpoint_wtn")?;
    let source = json!({"graph":gate["graph"],"plan":gate["plan"],"run":gate["run"],"attempt":gate["attempt"]});
    require(
        cp.as_object().is_some_and(|o| o.len() == 12)
            && cp["v"] == 6
            && gate["qualified"] == true
            && cp["source"] == source
            && digest(&gate["graph"])
            && digest(&gate["plan"])
            && gate["run"].as_u64().is_some_and(|n| n > 0)
            && gate["attempt"].as_u64().is_some_and(|a| a > 0)
            && cp["authority"] == json!([])
            && cp["promote"] == false,
        "checkpoint_header",
    )?;
    let batch = &gate["batch"];
    let valid = match batch["action"].as_str() {
        Some("check") => !ids.is_empty() && batch["size"] == ids.len(),
        Some("collect" | "idle") => ids.is_empty(),
        _ => false,
    };
    require(
        valid && cp["batch"] == *batch && cp.get("step") == Some(&gate["next"]),
        "checkpoint_batch",
    )?;
    let count = tasks(&cp, graph, ids)?;
    execution(repo, &cp, wtn, count)?;
    controls(files, repo, &cp["execution"]["vectors"])?;
    resale(files, repo, wtn)?;
    fixtures(files, repo, gate)
}
