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
    let hits = all(&mut a, json!(["search", "sparse balance"]));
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
    for s in ["comments", "annotations", "COMMENT"] {
        let q = a.tool(&json!({"q":format!("??{s}"),"remaining":4096}));
        assert_eq!(q["data"][0][2], "excluded", "{q}");
        assert_eq!(q["data"][1][3], "unchecked_text_drift");
    }
    let writes = a.tool(&json!({"q":"?ledger write","remaining":4096}));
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
        all(&mut a, json!(["why", "ledger write"])),
        all(&mut a, json!(["ledger write"]))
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

#[test]
fn discovery_uses_ascii_control_and_versioned_identifiers() {
    use sha2::{Digest, Sha256};
    let mut a = fresh();
    let show = all(&mut a, json!(["show", "lower_events"]));
    assert_eq!(show[1]["program"][0], 2);
    assert_eq!(all(&mut a, json!(["CEGIS"]))[0][1], "synthesize_verified");
    assert_eq!(all(&mut a, json!(["english"]))[0][0], 18);
    assert_eq!(
        all(&mut a, json!(["why", "localized_aliases"]))[0][2],
        "excluded"
    );
    for name in [
        "\u{c8fc}\u{c11d}",
        "l\u{0435}dger",
        "\u{00a0}append",
        "a\u{301}",
    ] {
        assert_eq!(
            a.request(&json!([56, [name], 512])).unwrap()[1]["fault"],
            "shape"
        );
        assert!(!a.tool(&json!({"q":name,"remaining":4096}))["fault"].is_null());
    }
    for r in all(&mut a, json!(["list", "*"])) {
        assert!(r[1].as_str().unwrap().is_ascii());
    }
    let schema = a.request(&json!([44])).unwrap();
    let src = |v: u8| json!([v, [[1, 1], [1, 0], [1, 2], [5, 1, [0, 1, 2]]]]);
    let old = src(1);
    let new = src(2);
    let compile = |a: &mut Agent, p: &Value| {
        let receipt = a.request(&json!([45, p])).unwrap();
        let key = hex::encode(Sha256::digest(
            serde_json::to_vec(&json!([1, schema[1], p])).unwrap(),
        ));
        assert_eq!(receipt[1], key);
        key
    };
    let k1 = compile(&mut a, &old);
    let k2 = compile(&mut a, &new);
    assert_ne!(k1, k2);
    let call = |a: &mut Agent, k: &str, p: &Value, actor: &[u8], name: &[u8]| {
        a.request(&json!([46, k, p, [actor, 10, name]]))
    };
    assert_eq!(call(&mut a, &k1, &new, b"a", b"id"), Err((31, 0)));
    let legacy = "\u{ac00}\u{d7a3}".as_bytes();
    assert_eq!(
        call(&mut a, &k1, &old, legacy, b"id").unwrap()[1],
        json!(format!("deposit {} 10 id\n", std::str::from_utf8(legacy).unwrap()).as_bytes())
    );
    assert_eq!(call(&mut a, &k2, &new, legacy, b"id"), Err((27, 0)));
    assert_eq!(call(&mut a, &k2, &new, b"x", legacy), Err((27, 2)));
    for b in 0..=u8::MAX {
        let ok = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.');
        assert_eq!(call(&mut a, &k2, &new, &[b], b"x").is_ok(), ok);
        assert_eq!(call(&mut a, &k2, &new, b"x", &[b]).is_ok(), ok);
    }
    for size in [0, 1, 99, 100, 101, 499, 500, 501] {
        let id = vec![b'x'; size];
        assert_eq!(
            call(&mut a, &k2, &new, &id, b"x").is_ok(),
            (1..=100).contains(&size)
        );
        assert_eq!(
            call(&mut a, &k2, &new, b"x", &id).is_ok(),
            (1..=500).contains(&size)
        );
    }
    let constant = json!([2, [[0, 1, legacy], [5, 12, [0]]]]);
    assert_eq!(a.request(&json!([45, constant])), Err((27, 0)));
    let bytes = json!([2, [[1, 3], [5, 7, [0]]]]);
    let pin = compile(&mut a, &bytes);
    assert_eq!(
        a.request(&json!([46, pin, bytes, [[0, 255, 35]]])).unwrap()[1],
        json!(b"check 00ff23\n")
    );
    let mut v1: Value = serde_json::from_str(include_str!("../streams/4.json")).unwrap();
    let mut earlier = None;
    for version in [1, 2] {
        v1[0] = json!(version);
        let pin = compile(&mut a, &v1);
        let result = a.request(&json!([46, pin, v1, [[97], [98], 10]])).unwrap();
        assert_eq!(*earlier.get_or_insert(result.clone()), result);
    }
}

#[test]
fn program_commit_resolves_the_isolated_host_and_replay_within_default_pages() {
    let mut a = fresh();
    let bridge: Value = serde_json::from_str(include_str!("../bridge/protocol.json")).unwrap();
    let perf: Value = serde_json::from_str(include_str!("../perf/protocol.json")).unwrap();
    let show = |a: &mut Agent, id: Value| {
        let page = a.tool(&json!({"call":"find","args":["show",id],"remaining":8192}));
        assert!(page["next"].is_null(), "{page}");
        assert_eq!(page["data"][1]["dispatch"], false);
        assert_eq!(page["data"][1]["retry"], false);
        page["data"][1].clone()
    };
    let p = show(&mut a, json!("program_commit"));
    let host = show(&mut a, p["host"].clone());
    let route = show(&mut a, p["cost"].clone());
    let schema = &bridge["matched"]["program"];
    assert_eq!(host["bin"], schema["bin"][0]);
    assert_eq!(host["bridge"], p["in"][1]);
    assert_eq!(p["max_B"], schema["max_stdin"]);
    assert!(bridge["argv"].as_array().unwrap().contains(&host["argv"]));
    assert_eq!(route["in"], perf["program"]["input"]);
    assert_eq!(route["scores"], perf["program"]["score"]);
    assert_eq!(route["work"], perf["program"]["work"]);
    assert_eq!(
        all(
            &mut a,
            json!([
                "guard",
                "plan_commit",
                "uses",
                "program_commit",
                "program_commit",
                "measured_by",
                "program_route",
                "wtn_program",
                "requires",
                "host_authority"
            ])
        ),
        vec![json!([1, 3])]
    );
}

#[test]
fn commit_view_links_both_host_grants_to_the_exact_trial_and_proof() {
    let mut a = fresh();
    for id in [
        533, 538, 563, 564, 565, 567, 568, 572, 575, 577, 578, 579, 582, 583,
    ] {
        let page = a.tool(&json!({"call":"find","args":["show",id],"remaining": 16384}));
        assert!(page["next"].is_null(), "{page}");
        assert_eq!(page["data"][0][0], id);
        assert_eq!(page["data"][1]["dispatch"], false);
    }
    let v = all(&mut a, json!(["show", "commit_view"]));
    let schema: Value = serde_json::from_str(include_str!("../bridge/protocol.json")).unwrap();
    let perf: Value = serde_json::from_str(include_str!("../perf/protocol.json")).unwrap();
    let scope: Value = serde_json::from_str(include_str!("../proof/ledger/scope.json")).unwrap();
    assert_eq!(v[0][0], 533);
    assert_eq!(v[1]["op"], schema["matched"]["view"]["op"]);
    let planner = all(&mut a, json!(["show", v[1]["plan"]]));
    assert_eq!(planner[0][1], "plan_reads");
    let rule = all(&mut a, json!(["show", planner[1]["check"]]));
    let proof = &scope["kernel"]["commit_view"];
    let writes = all(&mut a, json!(["show", "plan_writes"]));
    assert_eq!(
        writes[1]["in"].as_array().unwrap()[..2],
        proof["series"]["op"].as_array().unwrap()[..]
    );
    let costs = all(&mut a, json!(["show", writes[1]["cost"]]));
    assert_eq!(costs[1]["in"], perf["series"]["input"]);
    assert_eq!(costs[0][0], perf["series"]["id"]);
    assert_eq!(rule[0][1], "read_overlap");
    assert!(
        proof["proofs"]
            .as_array()
            .unwrap()
            .contains(&rule[1]["proof"])
    );
    assert_eq!(
        rule[1]["evidence"],
        "proof/ledger/scope.json#/kernel/commit_view/overlap"
    );
    let sample = a.request(&rule[1]["in"]).unwrap();
    assert_eq!(sample[2][2], proof["overlap"]["queries"][2]);
    for key in ["plan", "queries"] {
        assert_eq!(planner[1][key], schema["matched"]["view"][key]);
    }
    let binding = all(&mut a, json!(["show", v[1]["out"]]));
    assert_eq!(binding[1]["dispatch"], false);
    assert_eq!(binding[1]["retry"], false);
    assert_eq!(v[1]["dispatch"], false);
    let nav = all(&mut a, json!(["show", v[1]["route"]]));
    assert_eq!(nav[0][1], "view_route");
    assert_eq!(nav[1]["local"], json!([62, 10, "7.json", "8.json"]));
    assert_eq!(nav[1]["dispatch"], false);
    assert_eq!(nav[1]["retry"], false);
    assert_eq!(
        nav[1]["record"],
        json!(["sh", "ci/record.sh", "run_id", "view"])
    );
    let costs = all(&mut a, json!(["show", nav[1]["costs"]]));
    let bin = all(&mut a, json!(["show", costs[1]["bin"]]));
    let spec = &perf["view_bin"];
    assert_eq!(bin[0][0], spec["id"]);
    assert_eq!(bin[1]["bin"], schema["matched"]["view"]["bin"][0]);
    assert_eq!(bin[1]["work"], spec["work"]);
    assert_eq!(bin[1]["in"], spec["input"]);
    assert_eq!(bin[1]["scores"], spec["score"]);
    assert_eq!(bin[1]["retry"], false);
    assert!(a.request(&json!([62, 10, {}, {}, 3])).is_err());
    let prior = all(&mut a, json!(["show", nav[1]["append"]]));
    let case = &perf["append"];
    assert_eq!(prior[0][0], case["id"]);
    assert_eq!(prior[1]["in"], case["input"]);
    assert_eq!(prior[1]["work"], case["work"]);
    assert_eq!(prior[1]["source"], case["source"]);
    let lemma = all(&mut a, json!(["show", prior[1]["proof"]]));
    assert_eq!(lemma[0][1], "proof/ledger/Matched.lean");
    assert_eq!(case["rule"], schema["matched"]["add"]["funded"]);
    assert_eq!(prior[1]["retry"], false);
    assert_eq!(prior[1]["scores"], case["score"]);
    assert_eq!(
        scope["kernel"]["matched"]["funded"]["modes"],
        json!([72, 76])
    );
    assert!(a.request(&json!([62, 10, {}, {}, 2])).is_err());
    assert!(a.request(&json!([62, 10, {}, {}])).is_err());
    assert_eq!(v[1]["evidence"][0], perf["commit_view"]["source"]);
    assert_eq!(v[1]["evidence"][2], perf["commit_view"]["work"]);
    assert_eq!(v[1]["modes"], perf["commit_view"]["modes"]);
    for (i, key) in ["wtn_commit_view_native", "wtn_commit_view"]
        .into_iter()
        .enumerate()
    {
        let d = all(&mut a, json!(["show", key]));
        assert_eq!(d[0][2], "needs_bridge");
        assert_eq!(d[1]["bridge"], v[1]["modes"][i]);
        assert_eq!(d[1]["retry"], false);
        assert!(schema["argv"].as_array().unwrap().contains(&d[1]["argv"]));
        assert_eq!(
            all(
                &mut a,
                json!([
                    "guard",
                    "commit_view",
                    "uses",
                    key,
                    key,
                    "requires",
                    "host_authority",
                    key,
                    "checked_by",
                    "examples/evidence/joined.rs"
                ])
            ),
            vec![json!([1, 3])]
        );
    }
    for p in scope["kernel"]["commit_view"]["proofs"].as_array().unwrap() {
        assert!(
            include_str!("../proof/ledger/Check.lean")
                .contains(&format!("``{},", p.as_str().unwrap()))
        );
    }
}

#[test]
fn supply_review_connects_only_to_evidence_and_read_only_decisions() {
    let mut a = fresh();
    let spec = all(&mut a, json!(["show", "supply_review"]));
    assert_eq!(spec[0][0], 541);
    assert_eq!(spec[1]["job"], json!([65]));
    let decision = all(&mut a, json!(["show", spec[1]["out"]]));
    assert_eq!(decision[1]["dispatch"], false);
    assert_eq!(decision[1]["retry"], false);
    assert_eq!(decision[1]["faults"][4][0], 16);
    assert_eq!(
        all(
            &mut a,
            json!([
                "guard",
                "task_graph",
                "offers",
                "supply_review",
                "supply_review",
                "excludes",
                "retry_uncertain_write",
                "supply_review",
                "checked_by",
                "proof/ledger/Supply.lean"
            ])
        ),
        vec![json!([1, 3])]
    );
    let s: Value = serde_json::from_str(include_str!("../proof/ledger/scope.json")).unwrap();
    for p in s["kernel"]["supply"]["proofs"].as_array().unwrap() {
        assert!(
            include_str!("../proof/ledger/Check.lean")
                .contains(&format!("``{},", p.as_str().unwrap()))
        );
    }
}

#[test]
fn delivery_checks_have_no_consumption_or_payment_effect() {
    let mut a = fresh();
    let d = all(&mut a, json!(["show", "delivery_check"]));
    assert_eq!(d[1]["op"], 66);
    assert_eq!(d[1]["states"][3], "withheld");
    for key in ["dispatch", "retry", "consumed"] {
        assert_eq!(d[1][key], false);
    }
    assert_eq!(
        all(
            &mut a,
            json!([
                "guard",
                "task_graph",
                "offers",
                "delivery_check",
                "delivery_check",
                "checked_by",
                "proof/ledger/Delivery.lean"
            ])
        ),
        vec![json!([1, 2])]
    );
}

#[test]
fn delivery_stream_links_a_host_pin_to_a_checked_prefix() {
    let mut a = fresh();
    let spec = all(&mut a, json!(["show", "delivery_stream"]));
    assert_eq!(spec[1]["op"], 69);
    let input = all(&mut a, json!(["show", spec[1]["profile"]]));
    assert_eq!(input[1]["task"], "delivery_profile");
    let out = all(&mut a, json!(["show", spec[1]["out"]]));
    assert_eq!(out[1]["consumed"], false);
    assert_eq!(out[1]["retry"], false);
    assert_eq!(
        all(
            &mut a,
            json!([
                "guard",
                "delivery_stream",
                "requires",
                "delivery_profile",
                "delivery_cursor",
                "checked_by",
                "proof/ledger/Delivery.lean",
                "delivery_stream",
                "excludes",
                "implicit_write"
            ])
        ),
        vec![json!([1, 3])]
    );
    let s: Value = serde_json::from_str(include_str!("../proof/ledger/scope.json")).unwrap();
    for p in s["kernel"]["delivery"]["proofs"].as_array().unwrap() {
        assert!(
            include_str!("../proof/ledger/Check.lean")
                .contains(&format!("``{},", p.as_str().unwrap()))
        );
    }
}

#[test]
fn trial_entry_and_schema_replay_fit_separate_default_queries() {
    let mut a = fresh();
    for (term, id, key, want) in [
        ("local_trial", 529, "entry", json!({"op":"trial"})),
        ("trial frame", 584, "lf_B", json!([8192, 65536])),
        (
            "trial schema",
            560,
            "record",
            json!(["sh", "ci/record.sh", "run_id", "trial"]),
        ),
    ] {
        let hits = a.tool(&json!({"q":term}));
        assert_eq!(hits["n"], 1, "{hits}");
        let page = a.tool(&hits["data"][0]);
        assert!(page["next"].is_null(), "{page}");
        assert_eq!(page["data"][0][0], id, "{page}");
        assert_eq!(page["data"][1][key], want);
        assert_eq!(page["data"][1]["dispatch"], false);
    }
    assert_eq!(
        all(
            &mut a,
            json!([
                "guard",
                "local_trial",
                "offers",
                "trial_arguments",
                "trial_arguments",
                "checked_by",
                "ci/trial-grid.sh",
                "local_trial",
                "offers",
                "trial_frames",
                "trial_frames",
                "checked_by",
                "examples/trial-frames.rs"
            ])
        ),
        vec![json!([1, 4])]
    );
}

#[test]
fn current_trial_limits_require_the_live_tag_and_final_wire_length() {
    let mut agent = fresh();
    let frames = all(&mut agent, json!(["show", "trial_frames"]));
    let live = all(&mut agent, json!(["show", frames[1]["live"]]));
    assert_eq!(live[0][1], "trial_live");
    assert_eq!(
        live[1]["from"],
        json!(["tools/list", "zyme_trial", "_meta", Agent::TRIAL_FRAME_KEY])
    );
    let tag = json!(Agent::trial_frames());
    assert_eq!(tag, json!([1, frames[1]["lf_B"][0], frames[1]["lf_B"][1]]));
    let check = |value: Value, bytes: u64, status: &str| {
        let mut recipe = live[1]["task"].clone();
        recipe[2] = json!([value, bytes]);
        let reply = fresh().request(&json!([63, recipe])).unwrap();
        assert_eq!(
            reply[1]["data"],
            json!([{"status":status,"hold":status!="fits","dispatch":false,"retry":false}])
        );
    };
    for (n, verdict) in [
        (0, "unknown"),
        (4096, "fits"),
        (8192, "fits"),
        (8193, "reject"),
        (65536, "reject"),
        (65537, "close"),
    ] {
        check(tag.clone(), n, verdict);
    }
    for value in [
        Value::Null,
        json!([]),
        json!({"version":"0.5.0"}),
        json!([2, 8192, 65536]),
        json!([1, 4096, 65536]),
        json!([1, 8192, 65536, 0]),
        json!([1, 8192.0, 65536]),
    ] {
        check(value, 4096, "unknown");
    }
}

#[test]
fn install_search_resolves_one_pinned_example_without_approving_a_build() {
    let mut agent = fresh();
    let spec: Value =
        serde_json::from_str(include_str!("../src/agent/context/tasks/catalog.json")).unwrap();
    let install = &spec["install"];
    let mut call = Value::Null;
    for search in [
        "trial install",
        "install trial",
        "wtn-zyme-trial",
        "cargo install",
    ] {
        let found = agent.tool(&json!({"q":search,"remaining":4096}));
        assert_eq!(found["n"], 1, "{found}");
        let page = agent.tool(&found["data"][0]);
        assert!(page["next"].is_null(), "{page}");
        assert_eq!(page["data"][0][0], 566);
        let rule = &page["data"][1];
        assert_eq!(rule["target"], 529);
        assert_eq!(
            rule["source"],
            "src/agent/context/tasks/catalog.json#/install"
        );
        assert_eq!(rule["build_rev"], install["argv"][5]);
        assert_eq!(rule["origin"], 586);
        assert_eq!(rule["dispatch"], false);
        assert_eq!(rule["publish"], false);
        assert_eq!(rule["tool"], "zyme_trial");
        call = rule["check"].clone();
    }
    assert_eq!(
        all(
            &mut agent,
            json!([
                "guard",
                "local_trial",
                "offers",
                "trial_install",
                "trial_install",
                "requires",
                "host_authority"
            ])
        ),
        vec![json!([1, 2])]
    );
    let pin = install["argv"][5].as_str().unwrap();
    let proof: Value = serde_json::from_str(include_str!("../ci/trial-pin.json")).unwrap();
    let origin = agent.tool(&json!({"call":"find","args":["show",586],"remaining":4096}));
    assert!(origin["next"].is_null(), "{origin}");
    let spec = &origin["data"][1];
    assert_eq!(spec["dispatch"], false);
    assert_eq!(spec["publish"], false);
    assert_eq!(spec["frames"], 584);
    assert_eq!(
        spec["verify"],
        json!(["sh", "ci/trial-pin.sh", proof["source"][1], pin])
    );
    assert_eq!(spec["receipt"], "ci/trial-pin.json");
    assert!(pin.len() == 40 && pin.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!(
        install["argv"],
        json!([
            "cargo",
            "install",
            "--git",
            "https://github.com/kimjooyoon/wtn-zyme",
            "--rev",
            pin,
            "--locked",
            "--example",
            "wtn-zyme-trial",
            "--root",
            ".",
            env!("CARGO_PKG_NAME")
        ])
    );
    assert_eq!(install["auto_run"], false);
    assert_eq!(install["review_source"], true);
    assert_eq!(install["network"], "build only");
    assert_eq!(call, json!([63, ["run", "verify_install", ["$install"]]]));
    let verify = |candidate: &Value| {
        let mut frame = call.clone();
        frame[1][2][0] = candidate.clone();
        fresh().request(&frame).unwrap()[1].clone()
    };
    let ok = verify(install);
    assert_eq!(ok["data"][0]["sha256"], proof["descriptor"]);
    assert_eq!(ok["data"][0]["launch"], json!(["./bin/wtn-zyme-trial"]));
    assert_eq!(ok["data"][0]["tool"], "zyme_trial");
    assert_eq!(ok["data"][0]["scope"], "descriptor_only");
    assert_eq!(ok["data"][0]["dispatch"], false);
    assert_eq!(ok["data"][0]["publish"], false);
    let deny = |v: &Value| {
        let result = verify(v);
        assert_eq!(result["fault"], "integrity", "{result}");
        assert!(result["data"].is_null());
    };
    deny(&Value::Null);
    for key in install.as_object().unwrap().keys() {
        let mut v = install.clone();
        v.as_object_mut().unwrap().remove(key);
        deny(&v);
    }
    for (i, _) in install["argv"].as_array().unwrap().iter().enumerate() {
        let mut v = install.clone();
        v["argv"].as_array_mut().unwrap().remove(i);
        deny(&v);
    }
    for (i, value) in [
        (3, "https://invalid.example"),
        (5, "main"),
        (8, "wtn-zyme"),
        (10, ".."),
        (11, "deals"),
    ] {
        let mut v = install.clone();
        v["argv"][i] = json!(value);
        deny(&v);
    }
    let mut v = install.clone();
    v["argv"].as_array_mut().unwrap().push(json!("--force"));
    deny(&v);
    for (key, value) in [
        ("launch", json!(["./bin/wtn-zyme"])),
        ("auto_run", json!(true)),
        ("review_source", json!(false)),
        ("publish", json!(true)),
        ("network", json!(true)),
        ("cwd", json!(".")),
    ] {
        let mut v = install.clone();
        v[key] = value;
        deny(&v);
    }
}

#[test]
fn recover_reward_has_no_write_or_attribution_edge() {
    let mut a = fresh();
    let page = a.tool(&json!({"call":"find","args":["show","recover_reward"],"remaining":4096}));
    assert!(page["next"].is_null(), "{page}");
    assert_eq!(page["data"][0][0], 569);
    let entry = &page["data"][1];
    assert_eq!(entry["task"][1], "recover_reward");
    assert!(entry["attribution"].is_null());
    assert_eq!(entry["dispatch"], false);
    assert_eq!(entry["retry"], false);
    let scope: Value = serde_json::from_str(include_str!("../proof/ledger/scope.json")).unwrap();
    let spec = &scope["kernel"]["transfer"];
    for (i, key) in spec["terms"].as_array().unwrap().iter().enumerate() {
        assert_eq!(entry["terms"][4 + 2 * i], 1 << i);
        assert_eq!(&entry["terms"][5 + 2 * i], key);
    }
    for p in spec["proofs"].as_array().unwrap() {
        assert!(
            include_str!("../proof/ledger/Check.lean")
                .contains(&format!("``{},", p.as_str().unwrap()))
        );
    }
    assert_eq!(
        all(
            &mut a,
            json!([
                "guard",
                "task_graph",
                "uses",
                "recover_reward",
                "recover_reward",
                "checked_by",
                "proof/ledger/Transfer.lean",
                "recover_reward",
                "excludes",
                "retry_uncertain_write"
            ])
        ),
        vec![json!([1, 3])]
    );
}

#[test]
fn recover_intake_binds_the_complete_stored_read_and_holds_other_receipts() {
    let mut agent = fresh();
    let hits = all(&mut agent, json!(["search", "intake custody"]));
    assert_eq!(hits[0][1], "recover_intake");
    let entry = &all(&mut agent, json!(["show", hits[0][0]]))[1];
    let scope: Value = serde_json::from_str(include_str!("../proof/ledger/scope.json")).unwrap();
    let spec = &scope["kernel"]["intake"];
    assert_eq!(entry["task"][1], spec["task"][1]);
    assert_eq!(entry["read"][1], "check");
    assert_eq!(entry["dispatch"], false);
    assert_eq!(entry["retry"], false);
    for name in spec["proofs"].as_array().unwrap() {
        assert!(
            include_str!("../proof/ledger/Check.lean")
                .contains(&format!("``{},", name.as_str().unwrap()))
        );
    }
    assert_eq!(
        all(
            &mut agent,
            json!([
                "guard",
                "task_graph",
                "uses",
                "recover_intake",
                "recover_intake",
                "checked_by",
                "proof/ledger/Intake.lean",
                "recover_intake",
                "excludes",
                "retry_uncertain_write"
            ])
        ),
        vec![json!([1, 3])]
    );
    let invoke = |bound: bool, files: &Value, observed: &Value, next: Value| {
        let mut recipe = entry["task"].clone();
        recipe[2] = json!([bound, files, observed]);
        let result = fresh().request(&json!([63, recipe])).unwrap();
        let positions = |key: &str| {
            next.as_array()
                .unwrap()
                .iter()
                .enumerate()
                .filter_map(|(i, v)| (v == key).then_some(i))
                .collect::<Vec<_>>()
        };
        assert!(result[1]["next"].is_null());
        assert!(serde_json::to_vec(&result).unwrap().len() <= 384);
        assert_eq!(
            result[1]["data"],
            json!([{"stop":positions("stop"),"hold":positions("hold"),"review":positions("review"),"adoption":null,"retry":false,"dispatch":false}])
        );
    };
    let single = &spec["sample"][0];
    let file = json!([single[0]["file"]]);
    invoke(true, &file, single, json!(["stop"]));
    let mut unknown = single.clone();
    unknown[0]["collision"]["bytes"] = "unknown".into();
    unknown[0]["next"] = "hold".into();
    unknown[1]["intake"]["stored_bytes"] = 0.into();
    invoke(true, &file, &unknown, json!(["hold"]));
    for (path, replacement) in [
        ("/0/collision/v", json!(2)),
        ("/0/collision/bytes", json!("different")),
        ("/0/refused", json!("other_kit")),
        ("/0/next", json!("retry")),
        ("/0/collision/source", json!("batch")),
        ("/1/intake/created", json!(1)),
        ("/1/intake/stored_bytes", json!(1)),
        ("/1/intake/route_bytes", json!(1)),
        ("/1/intake/judged", json!(0)),
        ("/1/intake/v", Value::Null),
        ("/1/refused", json!(0)),
    ] {
        let mut bad = single.clone();
        *bad.pointer_mut(path).unwrap() = replacement;
        invoke(true, &file, &bad, json!(["hold"]));
    }
    let batch = &spec["sample"][1];
    let ids = json!([batch[0]["file"], batch[1]["file"], batch[2]["file"]]);
    let hold = json!(["hold", "hold", "hold"]);
    invoke(true, &ids, batch, json!(["stop", "review", "stop"]));
    invoke(false, &ids, batch, hold.clone());
    let mut changed = batch.clone();
    changed.as_array_mut().unwrap().swap(0, 1);
    invoke(true, &ids, &changed, hold.clone());
    let mut changed = batch.clone();
    changed[0]["kept"] = "foreign".into();
    invoke(true, &ids, &changed, hold.clone());
    let mut changed = batch.clone();
    changed.as_array_mut().unwrap().remove(1);
    invoke(true, &ids, &changed, hold.clone());
    invoke(true, &ids, &Value::Null, hold);
    let mut copies = vec![single[0].clone(); 64];
    let mut keys = vec![];
    for (i, row) in copies.iter_mut().enumerate() {
        row["file"] = json!(format!("k{i}"));
        keys.push(row["file"].clone());
    }
    let size = single[1]["intake"]["input_bytes"].as_u64().unwrap();
    copies.push(json!({"files":64,"refused":64,"intake":{
        "v":1,"judged":64,"created":0,"runs":1,"input_bytes":64*size,"stored_bytes":size,"route_bytes":65536}}));
    invoke(true, &json!(keys), &json!(copies), json!(vec!["stop"; 64]));
    copies[64]["intake"]["stored_bytes"] = json!(size + 1);
    invoke(true, &json!(keys), &json!(copies), json!(vec!["hold"; 64]));
    for n in [0, 65] {
        let keys = vec!["x"; n];
        let rejected = fresh()
            .request(&json!([63, ["run", "recover_intake", [true, keys, []]]]))
            .unwrap();
        assert_eq!(rejected[1]["fault"], "limit");
        assert!(rejected[1].get("data").is_none());
    }
}

#[test]
fn recovery_calls_and_cost_lookups_fit_the_default_page() {
    let mut a = fresh();
    for key in [
        "resume_read",
        "recover_reward",
        "recover_intake",
        "intake_observations",
    ] {
        let args = json!(["show", key]);
        let page = a.tool(&json!({"call":"find","remaining":8192,"args":args}));
        assert!(page["next"].is_null(), "{page}");
        assert_eq!(page["data"][0][1], key);
        let authority = if key == "resume_read" {
            "host"
        } else {
            "dispatch"
        };
        assert_eq!(page["data"][1][authority], false);
        assert_eq!(page["data"], json!(all(&mut a, args)));
        assert!(8192 - page["left"].as_u64().unwrap() <= 384);
        if key == "intake_observations" {
            assert_eq!(page["data"][1]["peer"], "wtn/reorder_start");
        }
    }
}

#[test]
fn intake_observations_bind_equal_outputs_to_their_own_costs() {
    let scope: Value = serde_json::from_str(include_str!("../proof/ledger/scope.json")).unwrap();
    let spec = &scope["kernel"]["intake"];
    let obs = &spec["observations"];
    let mut a = fresh();
    let graph = all(&mut a, json!(["show", "recover_intake"]));
    let node = all(&mut a, json!(["show", graph[1]["observations"]]));
    let view = &node[1]["view"];
    assert_eq!(
        scope.pointer(view[3].as_str().unwrap()),
        Some(&obs["rows"][5]["ns_rss_B"])
    );
    assert_eq!(obs["source"][1], spec["peer"][1]);
    assert!(obs["claim"].is_null());
    let rows = obs["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 6);
    for (i, row) in rows.iter().enumerate() {
        let n = [1, 4, 32][i / 2];
        assert_eq!(row["op"], ["check", "accept"][i % 2]);
        assert_eq!(row["n"], n);
        assert_eq!(row["equal"], true);
        for key in ["judged", "runs"] {
            assert_eq!(row["meter"][key], n);
        }
        assert_eq!(row["meter"]["created"], if i % 2 == 0 { 0 } else { n });
        assert_eq!(
            row["meter"]["route_bytes"],
            if n == 1 { 0 } else { n * 1024 }
        );
        for side in 0..2 {
            for cost in 0..2 {
                let mut values = row["raw"][side]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|pair| pair[cost].as_u64().unwrap())
                    .collect::<Vec<_>>();
                assert_eq!(values.len(), 5);
                values.sort_unstable();
                assert_eq!(row["ns_rss_B"][side][cost], values[2]);
            }
        }
    }
}

#[path = "capabilities/program_scope.rs"]
mod program_scope;
