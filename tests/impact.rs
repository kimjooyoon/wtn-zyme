use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};
use wtn_zyme::Agent;

fn meta() -> Value {
    json!([
        "a".repeat(40),
        "b".repeat(64),
        [1, "aarch64-apple-darwin", "chip", "15", "rust", 128, 16384],
        "r",
        "j"
    ])
}

fn pattern() -> Value {
    let key = "e".repeat(64);
    let report = json!([[9, 8], [7, 8], [5, 5], [[], []]]);
    json!({"v":1,"clock":"jsonl_roundtrip","order":["flat","pattern"],"scope":["shape_vs_dag","bytes_offsets_vs_bytes","full_vs_last"],"gate":"files_snapshot_payload_offsets","trials":[
        {"n":7,"pin":key,"payload":[1,key],"ledger":[1,key,key,1],"compile":[[6,2],[1,3],[9,7,301],[[],[]],[8,4,300]],"emit":report,"last":report}
    ]})
}

fn ask(a: &mut Agent, args: Value) -> Value {
    let r = a.tool(&json!({"call":"impact","args":args,"remaining":4096,"tokens":2048}));
    assert!(r["fault"].is_null(), "{r}");
    r["data"].clone()
}

#[test]
fn exact_edges_reveal_blockers_before_any_run() {
    let mut a = Agent::open(None).unwrap();
    let edges = a
        .request(&json!([56, ["edges", "pattern", "measured_by"]]))
        .unwrap();
    assert_eq!(
        edges[1]["data"][1],
        json!([119, "measured_by", 187, "pattern_emit"])
    );
    let c = a
        .request(&json!([56, ["edges", "lower_events", "consumed_by"]]))
        .unwrap();
    assert_eq!(c[1]["data"][0][2], 190);
    assert_eq!(ask(&mut a, json!(["patt"])), json!([[0, "unknown"]]));
    assert_eq!(
        ask(&mut a, json!([119]))[3],
        json!([192, "pattern_replay", "declared", "v2_full_to_full"])
    );
    assert_eq!(
        ask(&mut a, json!(["next"]))[0],
        json!([192, 190, "verify_equivalence", [], "declared"])
    );
    assert_eq!(
        ask(&mut a, json!([186, 1, "ns"])),
        json!([[186, 1, "unmeasured"]])
    );
    assert_eq!(ask(&mut a, json!(["comments"]))[0][2], "unmeasured");
    let schema: Value =
        serde_json::from_str(include_str!("../src/agent/context/calls/claims.json")).unwrap();
    for c in schema["consumers"].as_array().unwrap() {
        assert!(std::path::Path::new(c[3].as_str().unwrap()).is_file());
    }
}

#[test]
fn import_is_transactional_bounded_and_does_not_confer_use() {
    let mut a = Agent::open(None).unwrap();
    assert_eq!(a.request(&json!([60])).unwrap()[2], json!([16, 33, 34]));
    let rows = json!([[34,pattern()],[33,{"rust":{"transfers":5}}]]);
    let packet = json!([60, meta(), rows]);
    let stamp = a.request(&packet).unwrap();
    assert_eq!(stamp[0], 60);
    assert_eq!(
        ask(&mut a, json!(["next"]))[0],
        json!([192, 191, "blocked", ["v1"], "observed"])
    );
    assert_eq!(
        ask(&mut a, json!(["pattern_emit", 7, "ns"]))[0],
        json!(["ns", 5, 5, null, "observed"])
    );
    assert_eq!(ask(&mut a, json!([186, 7, "ns"]))[0][4], "uncertain");
    assert_eq!(ask(&mut a, json!([186, 7, "cycles"]))[0][4], "lower");
    assert_eq!(ask(&mut a, json!([187, 7, "cycles"]))[0][2], "unmeasured");
    assert_eq!(
        ask(&mut a, json!([186, 7, "tx_B"]))[0],
        json!(["tx_B", 6, 2, 0, "lower"])
    );
    assert_eq!(ask(&mut a, json!([119]))[3][2], "declared");
    assert_eq!(
        ask(&mut a, json!([191]))[0],
        json!([191, "verification", "observed", 5, "transfers"])
    );
    let mut duplicate = pattern();
    duplicate["trials"] = json!([duplicate["trials"][0], duplicate["trials"][0]]);
    let mut bad = pattern();
    bad["order"] = json!(["pattern", "flat"]);
    let mut invalid = pattern();
    invalid["trials"][0]["last"][1] = json!([1, -1]);
    for v in [
        json!([rows[1], rows[1]]),
        json!([[34, duplicate]]),
        json!([[34, bad]]),
        json!([[34, invalid]]),
        json!([[999, {}]]),
        json!([[16, {}]]),
    ] {
        assert!(a.request(&json!([60, meta(), v])).is_err());
        assert_eq!(ask(&mut a, json!(["source"]))[0], stamp[1]);
    }
    assert_eq!(a.request(&packet).unwrap(), stamp);
    a.request(&json!([60,meta(),[[16,{"totals":[0,0,0]}]]]))
        .unwrap();
    assert_eq!(ask(&mut a, json!([191]))[0][2], "declared");
    assert_eq!(ask(&mut a, json!([190]))[0][2], "empty");
    assert_eq!(ask(&mut a, json!([186, 7, "cycles"]))[0][2], "unmeasured");
}

#[test]
fn ordered_evidence_keeps_ties_and_does_not_assign_credit() {
    let mut a = Agent::open(None).unwrap();
    let r = meta()[0].clone();
    let before = json!([0, 0, true, false, 1, 2, 1, [9, 10, 2, 3, 13, 13], false]);
    let tie = json!([2, 0, true, false, 1, 2, 1, [9, 10, 5, 10, 13, 13], false]);
    let after = json!([3, 0, true, false, 1, 2, 1, [9, 10, 10, 11, 13, 13], true]);
    let rows = json!([before, tie, after]);
    let result = a.request(&json!([60, "ordered_reuse", r, rows])).unwrap();
    let invoke = |data: &str| {
        let mut child = Command::new("sh")
            .args(["ci/impact.sh", "ordered_reuse", r.as_str().unwrap()])
            .env("ZYME", env!("CARGO_BIN_EXE_wtn-zyme"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(data.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    };
    let input = format!("{before}\n{tie}\n{after}\n");
    let reply = invoke(&input);
    assert!(reply.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&reply.stdout).unwrap(),
        result
    );
    let bad = invoke(&(input + "["));
    assert!(!bad.status.success() && bad.stdout.is_empty());
    assert_eq!(result[1][5], json!([1, 1, 1]));
    assert_eq!(result[1][6], "unattributed");
    assert_eq!(ask(&mut a, json!([189, r, rows]))[0], result[1]);
    let permuted = a
        .request(&json!([60, "ordered_reuse", r, [tie, before, after]]))
        .unwrap();
    assert_eq!(result[1][5], permuted[1][5]);
    assert_ne!(result[1][3], permuted[1][3]);
    let mut bad = rows.clone();
    bad[1][8] = json!(true);
    assert_eq!(
        a.request(&json!([60, "ordered_reuse", r, bad])),
        Err((31, 1))
    );
    bad[1][7][3] = json!(12);
    assert_eq!(
        a.request(&json!([60, "ordered_reuse", r, bad])),
        Err((27, 1))
    );
    assert!(
        a.request(&json!([60, "ordered_reuse", "short", rows]))
            .is_err()
    );
    assert_eq!(ask(&mut a, json!(["source"])), json!(["no_receipt"]));
}

#[test]
fn existing_ci_outputs_feed_managed_lookup_and_fail_closed_on_drift() {
    let tmp = std::env::temp_dir().join(format!("zyme-impact-{}", std::process::id()));
    fs::create_dir(&tmp).unwrap();
    let bin = env!("CARGO_BIN_EXE_wtn-zyme");
    let write = |name: &str, value: Value| fs::write(tmp.join(name), value.to_string()).unwrap();
    write("21.json", meta()[2].clone());
    write("16.json", json!({"totals":[0,0,4]}));
    write("34.json", pattern());
    let collect = || {
        Command::new("sh")
            .arg("ci/impact.sh")
            .arg(&tmp)
            .env("ZYME", bin)
            .env("GITHUB_SHA", "a".repeat(40))
            .status()
            .unwrap()
    };
    assert!(collect().success());
    let receipt = fs::read(tmp.join("35.json")).unwrap();
    fs::write(tmp.join("16.json"), "{}{}").unwrap();
    assert!(!collect().success());
    assert_eq!(fs::read(tmp.join("35.json")).unwrap(), receipt);
    write("16.json", json!({"totals":[0,0,4]}));
    let start = || {
        Command::new(bin)
            .args(["17", "0"])
            .env_clear()
            .env("ZYME_IMPACT", &tmp)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    };
    let mut server = start();
    let mut pipe = server.stdin.take().unwrap();
    for req in [
        json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"zyme","arguments":{"call":"impact","args":[190]}}}),
    ] {
        writeln!(pipe, "{req}").unwrap()
    }
    drop(pipe);
    let out = server.wait_with_output().unwrap();
    assert!(out.status.success());
    let reply: Value = serde_json::from_str(
        std::str::from_utf8(&out.stdout)
            .unwrap()
            .lines()
            .last()
            .unwrap(),
    )
    .unwrap();
    let page: Value =
        serde_json::from_str(reply["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(
        page["data"][0],
        json!([190, "integration", "observed", 4, "events"])
    );
    write("16.json", json!({"totals":[0,0,4],"extra":1}));
    assert!(!start().wait_with_output().unwrap().status.success());
    fs::remove_dir_all(&tmp).unwrap();
}

#[test]
fn replay_evidence_is_local_to_declared_consumer_and_preserves_rollback() {
    let mut a = Agent::open(None).unwrap();
    let edge = a
        .request(&json!([56, ["edges", "pattern_replay", "compared_at"]]))
        .unwrap();
    assert_eq!(edge[1]["data"][0][2], 190);
    let x = "a".repeat(64);
    let y = "b".repeat(64);
    let report = json!({"totals":[1,1,64],"replay":{"v":1,"queries":10,"rejected_pins":2,
        "checked":[[x,x,64,true,x,y],[y,y,65,false,x,y]]}});
    let receipt = a.request(&json!([60, meta(), [[16, report]]])).unwrap();
    assert_eq!(receipt[2][5], json!([[192, 190, 1, 1, 2, 10]]));
    assert_eq!(ask(&mut a, json!(["repack"]))[0][2], "replayed");
    assert_eq!(
        ask(&mut a, json!(["next"]))[0],
        json!([192, 190, "replayed", [], "observed"])
    );
    let detail = ask(&mut a, json!([192]));
    assert_eq!(detail[4], json!([192, 191, "blocked", ["v1"], "declared"]));
    assert_eq!(detail[5], receipt[2][5][0]);
    assert_eq!(ask(&mut a, json!([192, 64, "cycles"]))[0][2], "unmeasured");
    for (i, v) in [
        (5, json!(x)),
        (3, json!(true)),
        (2, json!(0)),
        (1, json!("broken")),
    ] {
        let mut changed = report.clone();
        changed["replay"]["checked"][1][i] = v;
        assert!(a.request(&json!([60, meta(), [[16, changed]]])).is_err());
        assert_eq!(ask(&mut a, json!(["source"]))[0], receipt[1]);
    }
}
