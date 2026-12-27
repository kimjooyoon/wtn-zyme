use super::*;

macro_rules! pinned {
    ($($path:literal),+ $(,)?) => {
        Files::from([$(($path.to_owned(),include_bytes!(concat!("../../../../",$path)).to_vec())),+])
    };
}

fn put(files: &mut Files, path: &str, value: &Value) {
    files.insert(path.into(), serde_json::to_vec(value).unwrap());
}

struct Sample {
    files: Files,
    repo: Files,
    graph: Value,
    gate: Value,
    ids: Vec<String>,
}

impl Sample {
    fn verify(&self) -> Result<()> {
        check(&self.files, &self.repo, &self.graph, &self.gate, &self.ids)
    }
}

fn sample() -> Sample {
    let repo = pinned!(
        "ci/bulk.json",
        "ci/vectors.jsonl",
        "ci/bundle.json",
        "ci/stream.json",
        "ci/resale.json",
        "proof/ledger/resume.smt2",
        "proof/ledger/octets.smt2",
        "proof/ledger/recheck.smt2",
        "proof/ledger/usage.smt2",
        "proof/ledger/crash.smt2",
        "proof/ledger/spans.smt2",
        "proof/ledger/race.smt2",
        "proof/ledger/bundle.smt2",
        "proof/ledger/stream.smt2",
        "proof/ledger/Resale.smt2",
    );
    let mut files = Files::new();
    for name in ["bundle", "stream"] {
        let spec = read(&repo, &format!("ci/{name}.json")).unwrap();
        put(&mut files, &format!("{name}-gate.json"), &spec["gate"]);
    }
    let resale = read(&repo, "ci/resale.json").unwrap();
    put(&mut files, "resale.json", &resale["observed"]);
    put(&mut files, "resale-proof.json", &resale["proof"]);
    let mut edges = Vec::new();
    let mut tasks = Vec::new();
    let mut ids = Vec::new();
    let path = "wtn-zyme/tests/synthetic.rs";
    for line in std::str::from_utf8(&repo["ci/vectors.jsonl"])
        .unwrap()
        .lines()
    {
        let row: Value = serde_json::from_str(line).unwrap();
        let name = row[2].as_str().unwrap();
        edges.push(json!([row[1], "task_name", format!("task/{name}")]));
        if tasks.len() < 2 {
            ids.push(row[1].as_str().unwrap().to_owned());
            edges.push(json!([row[1], "checked_by", path]));
            tasks.push(json!([row[1], name, hash(name.as_bytes()), [path]]));
        }
    }
    let graph = json!({"edges":edges,"repo":{"wtn":[resale["source"][2]]},"files":{(path):[1,1,"a".repeat(40)]}});
    let source = json!({"graph":hash(&serde_json::to_vec(&graph).unwrap()),"plan":"b".repeat(64),"run":7,"attempt":2});
    let mut gate = source.clone();
    gate["qualified"] = json!(true);
    gate["next"] = json!(10);
    gate["targets"] = json!(10);
    gate["batch"] = json!({"action":"check","size":2});
    let models: Vec<_> = ["octets", "recheck", "usage", "crash", "spans", "race"]
        .into_iter()
        .map(|name| {
            let path = format!("proof/ledger/{name}.smt2");
            json!([path, hash(&repo[&path])])
        })
        .collect();
    let cp = json!({
        "v":6,"source":source,"step":10,"linked":2,"batch":gate["batch"],"tasks":tasks,
        "checks":[path],"models":models,"promote":false,"authority":[],
        "restart":{"model":hash(&repo["proof/ledger/resume.smt2"]),"ops":[860,863],
            "cuts":[0,1,1,2,0,0,3],"retained":1,"scopes":32,"dispatch":false,"promote":false},
        "execution":read(&repo,"ci/bulk.json").unwrap()
    });
    put(&mut files, "checkpoint.json", &cp);
    Sample {
        files,
        repo,
        graph,
        gate,
        ids,
    }
}

#[test]
fn current_receipt_binds_controls_tasks_and_models() {
    let mut s = sample();
    s.verify().unwrap();
    for (name, field, value) in [
        ("checkpoint.json", "/v", json!(5)),
        ("checkpoint.json", "/source/attempt", json!(3)),
        ("checkpoint.json", "/batch/size", json!(3)),
        ("checkpoint.json", "/step", json!(20)),
        ("checkpoint.json", "/restart/ops", json!([863, 860])),
        ("checkpoint.json", "/restart/cuts/2", json!(0)),
        ("checkpoint.json", "/tasks/1/2", json!("A".repeat(64))),
        (
            "checkpoint.json",
            "/tasks/0/3/0",
            json!("wtn-zyme/tests/other.rs"),
        ),
        ("checkpoint.json", "/checks", json!([])),
        ("checkpoint.json", "/execution/race/schedules", json!(1023)),
        ("bundle-gate.json", "/matrix/dispatch", json!(true)),
        ("stream-gate.json", "/proof/eager", json!("0".repeat(64))),
        ("resale.json", "/5", json!("verified")),
        ("resale-proof.json", "/dispatch", json!(true)),
    ] {
        let mut row = read(&s.files, name).unwrap();
        let saved = s.files[name].clone();
        *row.pointer_mut(field).unwrap() = value;
        put(&mut s.files, name, &row);
        assert!(s.verify().is_err(), "{name} {field}");
        s.files.insert(name.to_owned(), saved);
    }
    for path in s.repo.keys().cloned().collect::<Vec<_>>() {
        let saved = s.repo.remove(&path).unwrap();
        assert!(s.verify().is_err(), "{path}");
        s.repo.insert(path, saved);
    }
    s.ids.reverse();
    assert!(s.verify().is_err());
}

#[test]
fn collect_has_no_linked_tasks_and_no_checks() {
    let mut s = sample();
    s.gate["batch"]["action"] = json!("collect");
    s.ids.clear();
    let mut cp = read(&s.files, "checkpoint.json").unwrap();
    cp["batch"] = s.gate["batch"].clone();
    cp["linked"] = json!(0);
    cp["tasks"] = json!([]);
    put(&mut s.files, "checkpoint.json", &cp);
    assert!(s.verify().is_err());
    cp["checks"] = json!([]);
    put(&mut s.files, "checkpoint.json", &cp);
    s.verify().unwrap();
}

#[test]
fn pinned_suite_requires_two_sided_presence_unique_ranks_and_exact_overlap() {
    let mut s = sample();
    let suite = json!({"v":1,"kind":"synthetic","references":"required","digest":"e".repeat(64),
        "authority":[],"dispatch":false,"retry":false,"promote":false,
        "cases":5,"ids":2,"by_rank":[[1,3],[2,2]]});
    let mut receipt = json!({"suite":suite,"overlap":{"parallel_readers":256,"before":256,
        "pinned":256,"racing":256,"after_ack":256,"torn_snapshot":0}});
    put(&mut s.files, "fixtures.json", &receipt);
    assert!(s.verify().is_err());
    put(&mut s.repo, "ci/fixtures.json", &suite);
    s.verify().unwrap();
    s.gate["targets"] = json!(11);
    assert!(s.verify().is_err());
    s.gate["targets"] = json!(10);
    s.files.remove("fixtures.json");
    assert!(s.verify().is_err());
    receipt["overlap"]["torn_snapshot"] = json!(1);
    put(&mut s.files, "fixtures.json", &receipt);
    assert!(s.verify().is_err());
    receipt["overlap"]["torn_snapshot"] = json!(0);
    receipt["suite"]["by_rank"][1][0] = json!(1);
    put(&mut s.files, "fixtures.json", &receipt);
    put(&mut s.repo, "ci/fixtures.json", &receipt["suite"]);
    assert!(s.verify().is_err());
}

#[test]
fn single_unambiguous_document() {
    let mut map = Files::new();
    put(&mut map, "x", &json!({"a:b":["a:\"b",{"c":false}]}));
    read(&map, "x").unwrap();
    for invalid in [r#"{"x":[{"a":1,"\u0061":2}]}"#, "{}{}"] {
        map.insert("x".to_owned(), invalid.as_bytes().to_vec());
        assert!(read(&map, "x").is_err());
    }
}
