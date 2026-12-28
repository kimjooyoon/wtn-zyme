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
    let mut v1: Value = serde_json::from_str(include_str!("../../streams/4.json")).unwrap();
    let mut earlier = None;
    for version in [1, 2] {
        v1[0] = json!(version);
        let pin = compile(&mut a, &v1);
        let result = a.request(&json!([46, pin, v1, [[97], [98], 10]])).unwrap();
        assert_eq!(*earlier.get_or_insert(result.clone()), result);
    }
}

#[test]
fn edge_pages_fragments_and_scoped_inputs_keep_the_same_last_row() {
    let mut a = fresh();
    let open =
        a.tool(&json!({"call":"find","args":["edges","zyme","*",4],"take":0,"remaining":65536}));
    let id = &open["ref"];
    assert!(
        open.get("data").is_none() && open.get("n").is_some(),
        "{open}"
    );
    let n = open["n"].as_u64().unwrap();
    let last = n - 1;
    let q = json!({"get":id,"from":last,"take":1,"tokens":512,"remaining":4096});
    let page = a.tool(&q);
    assert_eq!(page["n"], n);
    assert_eq!(page["data"].as_array().unwrap().len(), 1);
    assert!(page.get("next").is_none());
    let edge = &page["data"][0];
    let fragment = a.tool(&json!({"get":id,"from":last,"at":0,"tokens":512,"remaining":4096}));
    assert_eq!(fragment["part"], edge.to_string());
    assert!(fragment.get("next").is_none());
    assert_eq!(
        a.tool(&json!({"get":id,"from":n,"remaining":4096}))["data"],
        json!([])
    );
    if n > 4096 {
        let rejected = a.tool(&json!({"call":"find","args":{"get":id},"remaining":4096}));
        assert_eq!(rejected["fault"], "limit");
        assert_eq!(rejected["at"], n);
    }
    let spec = json!([1,1,[["digest",{"1":[0]}]],[{"0":[0]}]]);
    for (fields, value) in [(json!([id, last]), edge), (json!([id, last, 3]), &edge[3])] {
        let task = |a: &mut Agent, args: Value| {
            a.tool(&json!({"call":"task","args":args,"remaining":8192,"tokens":2048}))
        };
        let plain = task(&mut a, json!(["run", spec, [value]]));
        let params = json!([{"2":fields}]);
        let denied = task(&mut a, json!(["scoped", spec, params, []]));
        assert!(denied.get("fault").is_some());
        let allow = task(&mut a, json!(["scoped", spec, params, [[0, fields]]]));
        assert!(plain["data"].is_array(), "{plain}");
        assert_eq!(allow["data"], plain["data"], "{allow}");
    }
    let mut other = fresh();
    assert!(other.tool(&q).get("fault").is_some());
    all(&mut a, json!(["edges", "zyme", "-*"]));
    assert_eq!(a.tool(&q), page);
    all(&mut a, json!(["edges", "zyme"]));
    assert!(a.tool(&q).get("fault").is_some());
}
