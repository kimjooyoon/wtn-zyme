use serde_json::{Value, json};
use wtn_zyme::Agent;

fn fresh() -> Agent {
    Agent::open(None).unwrap()
}

fn all(a: &mut Agent, args: Value) -> Vec<Value> {
    let mut q = json!({"call":"find","args":args});
    let mut out = vec![];
    loop {
        q["remaining"] = json!(16384);
        q["tokens"] = json!(512);
        let page = a.tool(&q);
        assert!(page["fault"].is_null(), "{page} {q}");
        out.extend_from_slice(page["data"].as_array().unwrap());
        if page["next"].is_null() {
            assert_eq!(page["n"], out.len());
            return out;
        }
        assert_eq!(page["next"]["from"], out.len());
        q = page["next"].clone()
    }
}

#[test]
fn discover_verify_and_replay_stream() {
    let mut a = fresh();
    let hits = all(&mut a, json!(["search", "희소 잔액"]));
    assert_eq!(hits[0][1], "compact_index");
    let index = all(&mut a, json!(["show", hits[0][0]]));
    let spec: Value = serde_json::from_str(include_str!("../streams/protocol.json")).unwrap();
    let scope: Value = serde_json::from_str(include_str!("../proof/ledger/scope.json")).unwrap();
    let layout = &spec["constraints"]["7"];
    let sparse = &scope["kernel"]["sparse"];
    for field in ["key", "mask", "tail", "inline"] {
        assert_eq!(index[1]["sparse"][field], layout["sparse"][field]);
    }
    assert_eq!(index[1]["sparse"]["width"], layout["width"]);
    for field in ["tail", "inline"] {
        assert_eq!(layout["sparse"][field], sparse[field]);
    }
    assert_eq!(layout["sparse"]["packed"], sparse["lanes"]);
    let lean = include_str!("../proof/ledger/Check.lean");
    for name in sparse["proofs"].as_array().unwrap() {
        let name = name.as_str().unwrap();
        assert!(lean.contains(&format!("``Book.Sparse.{name},")));
    }
    for name in layout["sparse"]["proofs"].as_array().unwrap() {
        assert!(lean.contains(&format!("``{},", name.as_str().unwrap())));
    }
    let tune = all(&mut a, json!(["show", "tune_stream"]));
    let frame = &tune[1]["example"];
    assert_eq!(frame[2], index[1]["example"][2]);
    let receipts = a.request(&index[1]["example"]).unwrap();
    for objective in 0..3 {
        let mut request = frame.clone();
        request[3] = json!(objective);
        let t = a.request(&request).unwrap();
        assert_eq!(t[4][4], json!([]));
        assert!(t[4][3].as_array().unwrap().iter().any(|r| r[0] == 7));
        let v = a
            .request(&json!([tune[1]["replay"][0], t[1], t[2], t[3], frame[2]]))
            .unwrap();
        assert_eq!(v[3], 3);
        for i in 0..3 {
            assert_eq!(v[5][i][2], receipts[1][i]);
        }
    }
    let checks = all(&mut a, json!(["why", hits[0][0]]));
    for path in [
        "proof/ledger/check.sh",
        "proof/ledger/Sparse.lean",
        "src/book/index/sparse.rs",
    ] {
        assert!(checks.iter().any(|v| v[3] == path));
    }
}

#[test]
fn registry_matches_live_calls_events_and_ports() {
    let mut a = fresh();
    let mut names = vec![];
    let mut page = a.tool(&json!({"tokens":4096,"take":64}));
    assert_eq!(page["data"][0], "find");
    names.extend_from_slice(page["data"].as_array().unwrap());
    let jobs = all(&mut a, json!(["list", "call"]));
    assert_eq!(jobs.iter().map(|r| r[1].clone()).collect::<Vec<_>>(), names);
    for name in names {
        assert_eq!(all(&mut a, json!(["show", name]))[1], json!({"q":name}));
        let d = a.tool(&json!({"q":name,"remaining":4096,"tokens":2048}));
        let row = &d["data"][0];
        assert!(
            row["example"]["call"] == name || row["call"] == name && row["requires"].is_string(),
            "{d}"
        )
    }
    let schema = a.request(&json!([10])).unwrap();
    let ops = all(&mut a, json!([4, "op"]));
    assert_eq!(ops.len(), schema[1].as_array().unwrap().len());
    for (node, ports) in ops.iter().zip(schema[1].as_array().unwrap()) {
        let d = &all(&mut a, json!([1, node[0]]))[1];
        assert_eq!(json!([d["op"], d["in"], d["out"], d["bits"]]), *ports);
        let rows = all(&mut a, json!([2, node[0]]));
        for ty in ports[1].as_array().unwrap() {
            assert!(
                rows.iter()
                    .any(|r| r[1] == "input" && r[2] == 400 + ty.as_u64().unwrap())
            )
        }
        assert!(
            rows.iter()
                .any(|r| r[1] == "output" && r[2] == 400 + ports[2].as_u64().unwrap())
        )
    }
    page = a.tool(&json!({"call":"events","tokens":4096,"remaining":4096}));
    let events = all(&mut a, json!([4, "event"]));
    assert_eq!(page["n"], events.len());
    for (i, event) in events.iter().enumerate() {
        let detail = all(&mut a, json!([1, event[0]]));
        assert_eq!(detail[1]["event"], i);
        assert_eq!(page["data"][i], event[1])
    }
    for check in all(&mut a, json!([4, "check"])) {
        let k = check[1].as_str().unwrap();
        assert!(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join(k)
                .is_file(),
            "{k}"
        );
    }
}

#[test]
fn direction_exclusions_and_unknowns_are_distinct() {
    let mut a = fresh();
    let d = all(&mut a, json!([6]));
    assert_eq!(d[0][1], "zyme");
    let goals = all(&mut a, json!(["list", "goal"]));
    for target in goals {
        assert!(d.contains(&json!([1, "targets", target[0], target[1]])));
        assert_eq!(target[2], "goal")
    }
    for n in all(&mut a, json!([4, "*", "excluded"])) {
        let reason = all(&mut a, json!(["why", n[0]]));
        for rel in ["because", "alternative", "checked_by"] {
            assert!(reason.iter().any(|r| r[1] == rel), "{reason:?}")
        }
    }
    for s in ["comments", "주석", "COMMENT"] {
        let q = a.tool(&json!({"q":format!("??{s}"),"remaining":4096}));
        assert_eq!(q["data"][0][2], "excluded", "{q}");
        assert_eq!(q["data"][1][3], "unchecked_text_drift");
    }
    let writes = a.tool(&json!({"q":"?원장 쓰기","remaining":4096}));
    assert_eq!(writes["data"][0][1], "append");
    assert_eq!(writes["data"][0][2], "needs_bridge");
    for arg in [
        json!(["?synthesizer_abc_987654"]),
        json!([3, 9999]),
        json!(["why", "does_not_exist"]),
    ] {
        assert_eq!(all(&mut a, arg), vec![json!([0, "unknown"])])
    }
    assert_eq!(
        all(&mut a, json!(["why", "원장 쓰기"])),
        all(&mut a, json!(["원장 쓰기"]))
    );
    assert_eq!(all(&mut a, json!(["signed_append"]))[0][2], "external");
}

#[test]
fn rss_limit_is_a_linkable_program_with_an_exact_integer_boundary() {
    let mut a = fresh();
    let show = all(&mut a, json!(["show", "rss_floor"]));
    let link = &show[1]["link"];
    assert_eq!(link[0], 19);
    let code = &a.request(link).unwrap()[1];
    for page in [4096u64, 16384, 65536] {
        for factor in [1u64, 1000, u64::MAX] {
            let limit = page.saturating_mul(factor);
            for base in [page, limit - 1, limit, limit.saturating_add(1), u64::MAX] {
                let trace = a
                    .request(&json!([34, code, [base, page, factor], []]))
                    .unwrap();
                assert_eq!(
                    trace[3],
                    json!([
                        1,
                        [
                            [0, base / factor],
                            [0, base / page],
                            [5, u128::from(base) >= u128::from(page) * u128::from(factor)]
                        ]
                    ])
                );
            }
        }
    }
    for input in [[1, 0, 1000], [1, 4096, 0]] {
        let result = a.request(&json!([34, code, input, []]));
        assert!(result.is_err() || result.unwrap()[3][0] != 1);
    }
}

#[test]
fn matched_routes_require_a_host_and_link_to_the_same_schema() {
    let mut a = fresh();
    let schema: Value = serde_json::from_str(include_str!("../bridge/protocol.json")).unwrap();
    for (key, mode, op) in [
        ("wtn_add", 72, 3),
        ("wtn_snapshot", 73, 0),
        ("wtn_add_native", 70, 3),
        ("wtn_snapshot_native", 71, 0),
    ] {
        let res = all(&mut a, json!(["show", key]));
        assert_eq!(res[0][2], "needs_bridge");
        assert_eq!(res[1]["bridge"], mode);
        assert_eq!(res[1]["mode"], op);
        assert!(schema["argv"].as_array().unwrap().contains(&res[1]["argv"]));
        let path = res[1]["schema"]
            .as_str()
            .unwrap()
            .strip_prefix("bridge/protocol.json#")
            .unwrap();
        assert_eq!(
            schema.pointer(path).unwrap()["modes"][mode.to_string()][0],
            op
        );
        assert_eq!(
            all(
                &mut a,
                json!([
                    "guard",
                    "matched_output",
                    "uses",
                    key,
                    key,
                    "requires",
                    "host_authority",
                    key,
                    "checked_by",
                    "bridge/check.sh"
                ])
            ),
            vec![json!([1, 3])]
        );
    }
}

#[test]
fn contracts_check_exact_keys_and_return_only_the_first_obstacle() {
    let mut a = fresh();
    let obligations = json!([
        8,
        ["zyme", "prioritizes", "exact_ledger"],
        ["zyme", "prioritizes", "agent_only"],
        ["zyme", "prioritizes", "bounded_context"],
        ["zyme", "targets", "os"],
        ["comments", "excluded"],
        ["comments", "because", "typed_dag"],
        ["comments", "alternative", "graph"],
        ["implicit_write", "excluded"],
        ["append", "requires", "host_authority"],
        ["append", "requires", "verify_before_commit"],
        ["lossy_money", "excluded"],
        ["runtime_lean", "excluded"],
        ["runtime_python", "excluded"],
        ["human_ui", "excluded"],
        ["speed_1000x", "goal"],
        ["memory_1000x", "goal"]
    ]);
    assert_eq!(all(&mut a, obligations), vec![json!([1, 16])]);
    let mismatch = all(
        &mut a,
        json!([
            "guard",
            ["compile", "available"],
            ["append", "available"],
            ["os", "available"]
        ]),
    );
    assert_eq!(mismatch[0], json!([0, 1, "mismatch"]));
    assert_eq!(mismatch[1][1], "append");
    assert_eq!(a.tool(&mismatch[2])["data"][1][3], "host_authority");
    for name in ["comment", "ghost", "??compile"] {
        assert_eq!(
            all(&mut a, json!([8, [name, "excluded"]]))[0],
            json!([0, 0, "unknown", 0])
        )
    }
    assert_eq!(
        all(&mut a, json!([8, ["append", "uses", 4567]]))[0],
        json!([0, 0, "unknown", 2])
    );
    assert_eq!(
        all(&mut a, json!([8, ["compile", "uses", "comments"]]))[0],
        json!([0, 0, "mismatch"])
    );
    assert_eq!(
        all(&mut a, json!([8, [20, "because", 4]]))[0],
        json!([1, 1])
    );
}

#[test]
fn authority_and_graph_traversal_are_session_bound() {
    for (mut a, host, cert) in [
        (fresh(), "needs_17", "needs_14_or_15"),
        (Agent::managed().unwrap(), "available", "needs_14_or_15"),
        (Agent::certified().unwrap(), "needs_17", "available"),
    ] {
        assert_eq!(all(&mut a, json!(["claim_issue"]))[0][2], host);
        assert_eq!(all(&mut a, json!(["extend"]))[0][2], cert);
        assert_eq!(
            all(&mut a, json!([8, ["issues", host], ["evolve", cert]]))[0],
            json!([1, 2])
        );
        assert_eq!(
            all(&mut a, json!([1, "packed_ledger"]))[1]["schema"],
            json!([51, 69])
        );
        assert_eq!(all(&mut a, json!([1, "ledger"]))[1], json!({"q":"ledger"}));
    }
    let mut a = fresh();
    assert_eq!(all(&mut a, json!(["run"]))[0][2], "needs_program");
    assert_eq!(all(&mut a, json!(["improve"]))[0][2], "needs_examples");
    a.tool(&json!({"call":"compile","args":[["const",2]],"remaining":4096}));
    assert_eq!(all(&mut a, json!(["run"]))[0][2], "available");
    assert_eq!(all(&mut a, json!(["improve"]))[0][2], "needs_examples");
    a.tool(&json!({"call":"learn","args":[[[0],1],[[1],2]],"remaining":4096}));
    assert_eq!(all(&mut a, json!(["improve"]))[0][2], "available");
    let path = all(&mut a, json!(["path", "append", "reconcile"]));
    assert_eq!(
        &path[1..],
        &[
            json!([42, "requires", 7, "host_authority"]),
            json!([7, "requires", 11, "reconcile"])
        ]
    );
    assert_eq!(
        all(&mut a, json!([5, "reconcile", "append"]))[0][1],
        "unreachable"
    );
    let b = all(&mut a, json!(["edges", "bool", "-output"]));
    assert!(b.iter().any(|r| r[3] == "xor"));
    assert!(b.iter().all(|r| r[3] != "add"));
    let wide = all(&mut a, json!([2, "zyme", "*", 4]));
    let unique = wide
        .iter()
        .map(Value::to_string)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(wide.len(), unique.len());
    assert!(wide.len() > 150)
}

#[test]
fn bounded_wire_queries_preserve_all_program_slots() {
    let mut a = fresh();
    for i in 1..=8 {
        assert_eq!(
            a.tool(&json!({"call":"compile","args":[["arg",0]],"remaining":4096}))["ref"],
            i
        )
    }
    let frame = a.request(&json!([56])).unwrap();
    assert_eq!(frame[0], 56);
    assert_eq!(frame[1]["data"][0]["call"], "find");
    let mut cursor = a.request(&json!([56, [4, "*"], 112])).unwrap()[1].clone();
    let mut rows = vec![];
    let mut cap = 112;
    loop {
        let s = serde_json::to_string(&cursor).unwrap();
        assert!(serde_json::to_vec(&s).unwrap().len() + 5 <= cap, "{cursor}");
        if let Some(page) = cursor["data"].as_array() {
            rows.extend_from_slice(page)
        }
        if cursor["next"].is_null() {
            break;
        }
        let mut q = cursor["next"].clone();
        assert_eq!(q["from"], rows.len());
        cap = q["tokens"].as_u64().unwrap_or(194) as usize;
        q["tokens"] = json!(cap);
        q["remaining"] = json!(8192);
        cursor = a.request(&json!([52, q])).unwrap()[1].clone();
    }
    assert_eq!(rows, all(&mut a, json!([4, "*"])));
    for _ in 0..12 {
        a.tool(&json!({"q":"??comments","remaining":4096}));
        a.tool(&json!({"q":"find"}));
    }
    assert_eq!(a.tool(&json!({"get":9}))["fault"], "reference");
    for id in 1..=8 {
        assert!(!a.tool(&json!({"get":id,"remaining":4096}))["data"].is_null())
    }
    assert_eq!(
        a.tool(&json!({"call":"run","args":[[123]],"ref":1}))["data"],
        json!([[123]])
    );
}

#[test]
fn malformed_queries_cannot_dispatch_or_spend_reserved_bytes() {
    let mut a = fresh();
    assert!(
        a.request(&json!([56,{"call":"claim_issue","args":[1]}]))
            .is_err()
    );
    assert!(a.request(&json!([56, [], true])).is_err());
    assert!(a.request(&json!([56, [], 200, 0])).is_err());
    assert!(a.request(&json!([56, [], 0])).unwrap()[1].is_null());
    let limit = a.tool(&json!({"q":"??comments","remaining":1100,"reserve":995}));
    assert_eq!(limit["need"], 112);
    assert!(limit["left"].as_u64().unwrap() >= 995);
    let first = a.tool(&json!({"q":"?compile","remaining":4096,"reserve":0}));
    assert_eq!(first["ref"], 1);
    for invalid in [
        json!([2, "compile", "xyz"]),
        json!([2, 1, "*", 5]),
        json!([3, ""]),
        json!([4, "bad"]),
        json!([8]),
        json!([8, ["append", "*"]]),
        json!([8, ["os", "available"], ["bad"]]),
        json!([8, ["x", "bogus", "y"]]),
        json!([8,["claim_issue",{"call":"claim_issue"}]]),
        json!([0, "z".repeat(97)]),
        json!([0, []]),
        json!([99]),
    ] {
        let err = a.tool(&json!({"call":"find","args":invalid,"remaining":4096}));
        assert!(err["fault"].is_string(), "{invalid} {err}")
    }
}

#[test]
fn string_vectors_match_nested_conditions() {
    let mut a = fresh();
    for clause in [
        json!(["comments", "excluded"]),
        json!(["append", "requires", "host_authority"]),
        json!(["comments", "available"]),
        json!(["append", "requires", "missing"]),
        json!(["missing", "defined"]),
        json!(["comments", "uses", "compile"]),
    ] {
        for n in 0..16 {
            let mut nested = vec![json!(8)];
            nested.extend((0..n).map(|_| json!(["compile", "available"])));
            nested.push(clause.clone());
            nested.extend((n + 1..16).map(|_| json!(["append", "requires", "host_authority"])));
            let mut flat = vec![json!("guard")];
            for row in &nested[1..] {
                flat.extend_from_slice(row.as_array().unwrap())
            }
            assert_eq!(
                all(&mut a, Value::Array(nested)),
                all(&mut a, Value::Array(flat))
            );
        }
    }
    assert_eq!(
        all(&mut a, json!(["edges", "append", "requires", "2"])),
        all(&mut a, json!([2, "append", "requires", 2]))
    );
    let mut too_many = vec![json!("guard")];
    for _ in 0..17 {
        too_many.extend([json!("compile"), json!("available")])
    }
    for bad in [
        Value::Array(too_many),
        json!(["guard", "comments"]),
        json!(["guard", "append", "requires"]),
        json!(["guard", "append", "requires", 7]),
        json!(["guard", "compile", "available", ["os", "goal"]]),
        json!(["guard", ["os", "goal"], "comments", "excluded"]),
        json!(["guard", "os", "goal", "trailing"]),
        json!(["guard", "os", "unknown", "wtn"]),
        json!(["edges", "append", "requires", "02"]),
    ] {
        let r = a.tool(&json!({"call":"find","args":bad,"remaining":4096}));
        assert_eq!(r["fault"], "shape", "{bad} {r}");
    }
}
