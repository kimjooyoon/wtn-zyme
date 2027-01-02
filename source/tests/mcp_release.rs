use aws_lc_rs::signature::{KeyPair, ML_DSA_87_SIGNING, PqdsaKeyPair};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    os::unix::fs::symlink,
    process::{Command, Output, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

fn hash(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

const EXE: &str = env!("CARGO_BIN_EXE_wtn-zyme-source");
const KEY: &str = "ZYME_MCP_ISSUER_SHA256";
const HEAD: &str = "ZYME_MCP_LATEST_SHA256";
const PROOF: &str = "ZYME_MCP_PROOF";
const REQUEST: &str = "ZYME_MCP_REQUEST";

fn run(command: &mut Command) -> Output {
    with_frames(command, &[])
}

fn with_frames(command: &mut Command, extra: &[Value]) -> Output {
    let managed = command.get_args().count() == 1;
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for frame in [
        json!({"id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}),
        json!({"method":"notifications/initialized"}),
        json!({"id":2,"method":"tools/list"}),
        if managed {
            json!({"id":3,"method":"tools/call","params":{"name":"zyme","arguments":{"call":"find","args":["guard","claim_issue","available"],"tokens":256,"remaining":4096}}})
        } else {
            json!({"id":3,"method":"tools/call","params":{"name":"zyme_graph","arguments":{"op":"repos"}}})
        },
    ].into_iter().chain(extra.iter().cloned()) {
        let mut msg = frame;
        msg["jsonrpc"] = json!("2.0");
        if writeln!(input, "{msg}").is_err() {
            break;
        }
    }
    drop(input);
    child.wait_with_output().unwrap()
}

const LOOKUPS: [&str; 5] = ["cutover", "handover", "custody", "rekey", "succession"];

fn catalog() -> Vec<Value> {
    let mut rows = Vec::new();
    for name in LOOKUPS {
        for args in [
            ["search", &format!("pq_{name}")],
            ["search", &format!("pq-{name}")],
            ["show", &format!("checkpoint.{name}")],
            ["show", &format!("wtn-zyme#checkpoint.{name}")],
        ] {
            rows.push(
                json!({"id":rows.len()+4,"method":"tools/call","params":{"name":"zyme",
              "arguments":{"call":"find","args":args,"tokens":512,"remaining":2048}}}),
            );
        }
    }
    rows.push(json!({"id":rows.len()+4,"method":"tools/call","params":{"name":"zyme",
       "arguments":{"call":"task","args":["run","pq_cutover",[[4]]],"tokens":512,"remaining":2048}}}));
    for task in ["pq_rekey", "pq_succession"] {
        for mode in 0..4 {
            rows.push(
                json!({"id":rows.len()+4,"method":"tools/call","params":{"name":"zyme",
           "arguments":{"call":"task","args":["run",task,[mode]],"tokens":512,"remaining":2048}}}),
            );
        }
    }
    for mode in 0..5 {
        rows.push(json!({"id":rows.len()+4,"method":"tools/call","params":{"name":"zyme",
          "arguments":{"call":"task","args":["run","blood_lean",[mode]],"tokens":512,"remaining":2048}}}));
    }
    let pin = "a1".repeat(32);
    for next in [
        Value::Null,
        json!(["wtn-asset", "pq-succession", pin, "first", "read"]),
    ] {
        rows.push(json!({"id":rows.len()+4,"method":"tools/call","params":{"name":"zyme",
          "arguments":{"call":"task","args":["run","pq_succession",[[pin,next]]],"tokens":512,"remaining":2048}}}));
    }
    for query in [
        json!([]),
        json!(["find", "Chain.lean", 0]),
        json!(["show", "wtn/Chain.lean"]),
        json!(["edges", "bytes/LivePrice.lean", 0]),
        json!(["impact", "proof/induction/price/PriceEvidence.lean", 0]),
        json!(["members", "deals", 0]),
        json!(["edits"]),
        json!([
            "impact",
            [
                "proof/ledger/Instances.lean",
                "proof/ledger/CommitView.lean"
            ],
            0
        ]),
    ] {
        rows.push(json!({"id":rows.len()+4,"method":"tools/call","params":{"name":"zyme",
          "arguments":{"call":"task","args":["run","blood_lean",[query]],"tokens":512,"remaining":2048}}}));
    }
    let table = [[2, 1, 101, 201, 0, 100, 200]];
    let trace = json!([[0, 1], table, [[0, 1, 0], [1, 1, 0]]]);
    let origins = json!([table, [[0, 1, 1], [1, 1, 0]], "?"]);
    let probe = [8, 2, 2, 1, 1];
    let receipt = json!([[[0, 1, 0], [6, 0, 1], [7, 0], [2, 2, 1], [7, 0], probe]]);
    for (task, args) in [
        ("pq_floor_ir", json!([4])),
        ("pq_floor_trace", trace),
        ("pq_floor_match", origins),
        ("receipt_log", receipt),
    ] {
        rows.push(
            json!({"id":rows.len()+4,"method":"tools/call","params":{"name":"zyme",
          "arguments":{"call":"task","args":["run",task,args],"tokens":512,"remaining":2048}}}),
        );
    }
    rows
}

fn readback(rows: &[Value]) {
    let end = 4 * LOOKUPS.len();
    assert_eq!(rows.len(), end + 28);
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row["id"], i + 4);
        assert_eq!(row["result"]["isError"], false);
        let text = row["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.len() <= 512);
        let response: Value = serde_json::from_str(text).unwrap();
        assert!(response.get("next").is_none(), "{i} {response}");
        let data = &response["data"];
        if i > end {
            let p = &data[0]["preview"];
            assert_eq!(data[0]["dispatch"], false);
            assert_eq!(data[0]["authority"], "none");
            if i >= end + 24 {
                assert_eq!(p["retry"], false);
                if i == end + 24 {
                    assert_eq!(p["task"], "pq_floor_trace");
                    assert_eq!(p["proof"], "proof/floortrace/Program.lean");
                } else if i == end + 27 {
                    assert_eq!(p["codes"], "+@n+?e");
                    assert_eq!(p["balance_delta"], 0);
                } else if i == end + 26 {
                    assert_eq!(p["starts"], "00000000000000001");
                    assert_eq!(p["ends"], Value::Null);
                    assert_eq!(p["unknown"], json!([0, 0, 1]));
                    assert_eq!(p["verified"], false);
                } else {
                    assert_eq!(p["first_code"], 0);
                    assert_eq!(p["codes"], json!(["56", "26"]));
                    assert_eq!(p["stored"], json!([1, 1]));
                    assert_eq!(p["verified"], false);
                }
                continue;
            }
            if i >= end + 16 {
                assert_eq!(p["status"], "index_only");
                match i - end {
                    16 => assert!(p["modules"].as_u64().unwrap() > 250),
                    17 => assert!(
                        p["rows"]
                            .as_array()
                            .unwrap()
                            .contains(&json!(["wtn/Chain.lean", "wtn"]))
                    ),
                    18 => assert_eq!(p["scope"], "wtn"),
                    19 => assert_eq!(p["rows"][0][0], "imports"),
                    20 => assert!(p["rows"].as_array().unwrap().contains(&json!(["bytes"]))),
                    21 => assert_eq!(p["rows"][0][1], "deals"),
                    22 => assert_eq!(p["plan"], json!(["sh", "ci/blood/check.sh", "edits"])),
                    23 => assert_eq!(p["rows"], json!([["ledger"]])),
                    _ => unreachable!(),
                }
                continue;
            }
            if (9..=13).contains(&(i - end)) {
                let key = ["kernel", "append", "packet", "pin", "fallback"][i - end - 9];
                assert!(p.get(key).is_some());
                continue;
            }
            for key in ["verified", "sign", "activation", "write", "retry", "ready"] {
                assert_eq!(p[key], false);
            }
            match i - end {
                1 => assert_eq!(p["id"], "wtn.native.pq-rekey.1"),
                2 => assert_eq!(p["pins"].as_array().unwrap().len(), 8),
                3 => assert_eq!(p["each_read"], "new_challenge"),
                4 => assert_eq!(p["lost_quorum"], "hold"),
                5 => assert_eq!(p["id"], "wtn.native.pq-succession.1"),
                6 => assert_eq!(p["suite"], "wtn.native.ml-dsa-87.1"),
                7 => assert_eq!(p["read"][1], "read"),
                8 => assert_eq!(p["ack_lost"], "read_only"),
                14 | 15 => assert_eq!(
                    p["prefix"],
                    json!([
                        "wtn-asset",
                        "pq-succession",
                        "a1".repeat(32),
                        "first",
                        "read"
                    ])
                ),
                _ => unreachable!(),
            }
            continue;
        }
        if i == end {
            let p = &data[0]["preview"];
            assert_eq!(p["source"], json!([17, 88, 3]));
            assert_eq!(p["scope"], "reported_bytes_only");
            assert_eq!(data[0]["dispatch"], false);
            assert_eq!(data[0]["authority"], "none");
            continue;
        }
        let name = LOOKUPS[i / 4];
        assert_eq!(
            data[0],
            json!([
                2250 + i / 4,
                format!("checkpoint.{name}"),
                "available",
                "wire"
            ])
        );
        if i % 4 >= 2 {
            assert_eq!(data[1]["args"][1], format!("pq_{name}"));
            assert_eq!(data[1]["authority"], "none");
            assert_eq!(data[1]["dispatch"], false);
            assert_eq!(data[1]["retry"], false);
        }
    }
}

fn denied(cmd: &mut Command) {
    let o = run(cmd);
    assert_eq!(o.status.code(), Some(2));
    assert!(o.stdout.is_empty());
}

#[test]
fn mcp_requires_external_pins_on_every_start_before_any_rpc() {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let dir = std::env::temp_dir().join(format!(
        "zyme-release-{}-{}",
        std::process::id(),
        now.as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    let graph = json!({"v":1,"limit":400,"epoch":hash(b"synthetic"),"repo":{},"files":{},"before":{},
        "nodes":[],"edges":[],"defines":{},"copies":{},"hold":[],"unresolved":[],"review":[],"ok":true});
    let data = serde_json::to_vec(&graph).unwrap();
    fs::write(dir.join("graph"), &data).unwrap();
    let cmd = |bytes: &[u8]| {
        let mut cmd = Command::new(EXE);
        cmd.env_clear()
            .current_dir(&dir)
            .args(["17", "graph", &hash(bytes)]);
        cmd
    };
    let policy = Command::new(EXE)
        .env_clear()
        .args(["17", "87"])
        .output()
        .unwrap();
    let policy: Value = serde_json::from_slice(&policy.stdout).unwrap();
    assert_eq!(policy["host"], json!([KEY, HEAD, PROOF]));
    assert_eq!(policy["unsigned_mcp"], false);
    denied(&mut cmd(&data));
    let key = PqdsaKeyPair::from_seed(&ML_DSA_87_SIGNING, &[88; 32]).unwrap();
    let public = key.public_key().as_ref();
    let issuer = hash(public);
    let start = now.as_secs();
    let end = start + 300;
    let window = json!([start, end]).to_string();
    let draft = run(cmd(&data).env(KEY, &issuer).env(REQUEST, &window));
    assert!(
        draft.status.success(),
        "{:?}",
        String::from_utf8_lossy(&draft.stderr)
    );
    let row: Value = serde_json::from_slice(&draft.stdout).unwrap();
    assert_eq!(row["serve"], false);
    let bytes = hex::decode(row["message_hex"].as_str().unwrap()).unwrap();
    let latest = hash(&bytes);
    assert_eq!(row["sha256"], latest);
    let message: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(message[6][2], hash(&fs::read(EXE).unwrap()));
    assert_eq!(message[6][3], hash(&data));
    let mut proof = [start.to_be_bytes().as_slice(), &end.to_be_bytes(), public].concat();
    let mut sig = vec![0; 4627];
    assert_eq!(key.sign(&bytes, &mut sig).unwrap(), sig.len());
    proof.extend_from_slice(&sig);
    fs::write(dir.join("proof"), &proof).unwrap();
    let launch = |graph: &[u8]| {
        let mut c = cmd(graph);
        c.env(KEY, &issuer).env(HEAD, &latest).env(PROOF, "proof");
        c
    };
    let host = || {
        let mut c = Command::new(EXE);
        c.env_clear().current_dir(&dir).arg("17");
        c
    };
    denied(&mut host());
    denied(
        host()
            .env(KEY, &issuer)
            .env(HEAD, &latest)
            .env(PROOF, "proof"),
    );
    let offer = run(host().env(KEY, &issuer).env(REQUEST, &window));
    assert!(offer.status.success());
    let offer: Value = serde_json::from_slice(&offer.stdout).unwrap();
    let subject = hex::decode(offer["message_hex"].as_str().unwrap()).unwrap();
    let plan: Value = serde_json::from_slice(&subject).unwrap();
    assert_eq!(plan[0], policy["managed"]["id"]);
    assert_ne!(plan[0], message[0]);
    assert_eq!(plan[6]["exe"], message[6][2]);
    assert_eq!(plan[6]["context"], hash(b"[null,null]"));
    let mut other = proof[..16 + public.len()].to_vec();
    assert_eq!(key.sign(&subject, &mut sig).unwrap(), sig.len());
    other.extend_from_slice(&sig);
    fs::write(dir.join("managed"), other).unwrap();
    let start_host = || {
        let mut c = host();
        c.env(KEY, &issuer)
            .env(HEAD, hash(&subject))
            .env(PROOF, "managed");
        c
    };
    denied(
        launch(&data)
            .env(HEAD, hash(&subject))
            .env(PROOF, "managed"),
    );
    denied(start_host().env(HEAD, &latest));
    denied(start_host().env("ZYME_IMPACT", "absent"));
    let calls = catalog();
    let output = with_frames(&mut start_host(), &calls);
    assert!(
        output.status.success(),
        "{:?}",
        String::from_utf8_lossy(&output.stderr)
    );
    let host_frames: Vec<Value> = serde_json::Deserializer::from_slice(&output.stdout)
        .into_iter()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(host_frames.len(), 3 + calls.len());
    readback(&host_frames[3..]);
    assert_eq!(host_frames[1]["result"]["tools"][0]["name"], "zyme");
    let result: Value = serde_json::from_str(
        host_frames[2]["result"]["content"][0]["text"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(result["data"], json!([[1, 1]]), "{result}");
    let good = run(&mut launch(&data));
    assert!(
        good.status.success(),
        "{:?}",
        String::from_utf8_lossy(&good.stderr)
    );
    let frames: Vec<Value> = serde_json::Deserializer::from_slice(&good.stdout)
        .into_iter()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(frames.len(), 3);
    assert_eq!(frames[1]["result"]["tools"][0]["name"], "zyme_graph");
    assert_eq!(frames[2]["result"]["isError"], false, "{frames:?}");
    denied(launch(&data).env_remove(HEAD));
    denied(launch(&data).env(HEAD, hash(b"replacement")));
    denied(launch(&data).env(KEY, hash(b"other")));
    denied(launch(&data).env(REQUEST, window));
    symlink("proof", dir.join("link")).unwrap();
    denied(launch(&data).env(PROOF, "link"));
    let mut changed = data.clone();
    changed.push(b'\n');
    fs::write(dir.join("graph"), &changed).unwrap();
    denied(&mut launch(&changed));
    fs::write(dir.join("graph"), &data).unwrap();
    *proof.last_mut().unwrap() ^= 1;
    fs::write(dir.join("proof"), proof).unwrap();
    denied(&mut launch(&data));
    fs::remove_dir_all(&dir).unwrap();
}
