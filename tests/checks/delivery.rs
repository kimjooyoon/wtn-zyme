#[test]
fn delivery_checks_preserve_each_id_without_returning_the_body() {
    use sha2::{Digest, Sha256};
    let mut a = Agent::open(None).unwrap();
    let digest = |s: &str| hex::encode(Sha256::digest(s.as_bytes()));
    let left = "delivery A";
    let right = "delivery B";
    let expected = json!([
        ["order.1", digest(left)],
        ["order.2", digest(right)],
        ["copy", digest(left)]
    ]);
    let page = json!({"items":[left,right,0]});
    let out = drive(&mut a, json!([66, expected, page]));
    assert_eq!(out[1], json!([true, null, false]));
    assert_eq!(out[2], json!([0, 0, 0]));
    assert!(!out.to_string().contains("delivery"));
    assert_eq!(
        task(&mut a, json!(["run", "delivery_check", [expected, page]]))["data"],
        json!([out])
    );
    assert_eq!(
        drive(&mut a, json!([66,expected,{"items":[left,right,left]}])),
        out
    );
    let mismatch = drive(&mut a, json!([66,expected,{"items":[left,0,0]}]));
    assert_eq!(mismatch[2], json!([0, 2, 0]));
    assert_ne!(mismatch[3], out[3]);
    assert_eq!(
        drive(&mut a, json!([66,expected,{"items":[left],"next_index":1}]))[1],
        json!([false, 1, false])
    );
    let hidden = json!({"withheld":"not_paid","bytes":10,"sha256":digest(left)});
    let report = drive(
        &mut a,
        json!([66,expected,{"items":[hidden,{"id":"order.2","error":"absent"},"wtn-z1:10:data"]}]),
    );
    assert_eq!(report[2], json!([3, 4, 5]));
    assert_eq!(
        drive(&mut a, json!([66,[["x",null]],{"items":[left]}]))[2],
        json!([1])
    );
    for invalid in [
        json!({"items":[left,0,1]}),
        json!({"items":[0,right,left]}),
        json!({"items":[2,right,left]}),
        json!({"items":[hidden,0,left]}),
        json!({"items":[left]}),
        json!({"items":[left],"next_index":2}),
        json!({"items":[left,right,left],"next_index":3}),
        json!({"items":[left,right,left],"revision":"snapshot"}),
        json!({"items":[left,{"id":"other","error":"missing"},left]}),
        json!({"positions":[0,0,0],"rows":[[4]]}),
    ] {
        assert!(a.request(&json!([66, expected, invalid])).is_err());
    }
    assert!(
        a.request(&json!([66,[["x",null],["x",null]],{"items":[left,right]}]))
            .is_err()
    );
}

#[test]
fn delivery_route_checks_all_baselines_and_exact_thresholds() {
    let mut a = Agent::open(None).unwrap();
    let table = json!([
        [100, 200, 100, 100],
        [100, 200, 100, 100],
        [100, 200, 100, 100],
        [97, 206, 103, 97]
    ]);
    let ok = json!([67, 3, 0, false]);
    assert_eq!(drive(&mut a, json!([67, 2, table])), ok);
    assert_eq!(
        task(&mut a, json!(["run", "delivery_route", [2, table]]))["data"],
        json!([ok])
    );
    assert_eq!(
        drive(&mut a, json!([67, 1, table])),
        json!([67, 1, 8, false])
    );
    let job = drive(&mut a, json!([67]));
    assert_eq!(job[0], 19);
    assert_eq!(drive(&mut a, job)[0], 19);
    for j in 0..4 {
        let mut v = table.clone();
        v[3][j] = json!(v[3][j].as_u64().unwrap() + 1);
        assert_eq!(drive(&mut a, json!([67, 256, v])), json!([67, 1, 7, false]));
    }
    for i in 0..3 {
        let mut v = table.clone();
        v[i][0] = json!(99);
        assert_eq!(
            drive(&mut a, json!([67, 256, v])),
            json!([67, 1, 1 << i, false])
        );
    }
    for (row, col, x) in [(0, 0, 0), (1, 3, 101), (2, 0, 201), (3, 2, u64::MAX)] {
        let mut v = table.clone();
        v[row][col] = json!(x);
        assert!(a.request(&json!([67, 256, v])).is_err());
    }
}

fn reading(bodies: &[&str], repeat: bool, budget: usize, modern: bool) -> Value {
    use sha2::{Digest, Sha256};
    let exe = "a".repeat(64);
    let metrics = json!([
        [100, 120, 100, 100],
        [100, 120, 100, 100],
        [100, 120, 100, 100],
        [70, 90, 99, 50]
    ]);
    let profile = json!([
        [
            exe,
            "--buyer",
            modern,
            bodies.len(),
            bodies[0].len(),
            repeat
        ],
        metrics,
        metrics
    ]);
    let p = drive(&mut Agent::open(None).unwrap(), json!([68, profile]));
    let wanted = bodies
        .iter()
        .enumerate()
        .map(|(i, text)| {
            json!([
                format!("k{i}"),
                hex::encode(Sha256::digest(text.as_bytes())),
                text.len()
            ])
        })
        .collect::<Vec<_>>();
    json!([69, [exe, "--buyer", modern, p[1], budget], profile, wanted])
}

fn response(id: usize, page: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"result":{"structuredContent":page,"content":[],"resultType":"complete"}})
}

#[test]
fn delivery_holdout_veto_only_permits_serial_reads() {
    let mut a = Agent::open(None).unwrap();
    let mut start = reading(&["foo", "bar"], false, 0, false);
    for sample in 1..=2 {
        let mut data = start[2].clone();
        data[sample][3][2] = 104.into();
        let decision = drive(&mut a, json!([68, data]));
        assert_eq!(decision[2], 1);
        assert_eq!(decision[3][sample - 1], 7);
        assert_eq!(
            task(&mut a, json!(["run", "delivery_profile", [data]]))["data"],
            json!([decision])
        );
    }
    start[2][2][3][0] = 89.into();
    start[2][2][3][1] = 124.into();
    assert!(a.request(&start).is_err());
    start[1][3] = drive(&mut a, json!([68, start[2]]))[1].clone();
    let mut step = drive(&mut a, start);
    let token = step[1].clone();
    for (i, text) in ["foo", "bar"].iter().enumerate() {
        assert_eq!(step[3]["params"]["name"], "read");
        assert_eq!(
            step[3]["params"]["arguments"],
            json!({"id":format!("k{i}")})
        );
        let mut reply = response(i + 1, json!({"value":text}));
        reply["result"]
            .as_object_mut()
            .unwrap()
            .remove("resultType");
        step = drive(&mut a, json!([69, token, reply]));
    }
    assert_eq!(step, json!([69, token, 2, null]));
}

#[test]
fn delivery_cursor_uses_only_the_verifiable_prefix_and_resets_references() {
    let mut a = Agent::open(None).unwrap();
    let start = reading(&["zzz"; 5], true, 9, true);
    let first = drive(&mut a, start.clone());
    let token = &first[1];
    assert_eq!(first[3]["params"]["name"], "reads");
    assert_eq!(
        first[3]["params"]["arguments"],
        json!({"ids":["k0","k1"],"max_bytes":9,"same_text":true})
    );
    let page = |id, next, items| {
        json!([
            69,
            token,
            response(id, json!({"items":items,"next_index":next}))
        ])
    };
    let next = drive(&mut a, page(1, json!(1), json!(["zzz"])));
    assert_eq!(next[2], 1);
    assert_eq!(next[3]["params"]["arguments"]["ids"], json!(["k1", "k2"]));
    assert_eq!(next[3]["id"], 2);
    let ok = drive(&mut a, page(2, Value::Null, json!(["zzz", 0])));
    assert_eq!(ok[2], 3);
    assert_eq!(ok[3]["params"]["arguments"]["ids"], json!(["k3", "k4"]));
    let last = page(4, Value::Null, json!(["zzz", 0]));
    assert_eq!(drive(&mut a, last.clone()), json!([69, token, 5, null]));
    assert!(a.request(&last).is_err());
    drive(&mut a, start);
    drive(&mut a, page(1, json!(1), json!(["zzz"])));
    assert!(a.request(&page(2, Value::Null, json!([0, 0]))).is_err());
    assert!(a.request(&page(2, Value::Null, json!(["zzz", 0]))).is_err());
}

#[test]
fn delivery_stream_rejects_skips_unknown_untrusted_or_crossed_reads_and_drops_state() {
    let mut a = Agent::open(None).unwrap();
    let start = reading(&["foo", "bar"], false, 13, true);
    for (idx, value) in [
        (0, json!("b".repeat(64))),
        (1, json!("--ledger-buyer")),
        (2, json!(false)),
        (3, Value::Null),
        (4, json!(6)),
        (4, json!(1048577)),
    ] {
        let mut bad = start.clone();
        bad[1][idx] = value;
        assert!(a.request(&bad).is_err());
    }
    for (idx, value) in [
        (0, json!("k0")),
        (1, start[3][0][1].clone()),
        (1, Value::Null),
        (2, json!(4)),
    ] {
        let mut bad = start.clone();
        bad[3][1][idx] = value;
        assert!(a.request(&bad).is_err());
    }
    let mut other = start[2].clone();
    other[2][3][3] = 49.into();
    assert!(a.request(&json!([68, other])).is_err());
    let ok = response(1, json!({"items":["foo","bar"],"next_index":null}));
    let mut bad = vec![];
    for (key, value) in [
        ("jsonrpc", json!("1.0")),
        ("id", json!(2)),
        ("error", Value::Null),
    ] {
        let mut r = ok.clone();
        r[key] = value;
        bad.push(r);
    }
    for (key, value) in [
        ("isError", json!(true)),
        ("resultType", json!("incomplete")),
        ("content", json!(["foo"])),
    ] {
        let mut r = ok.clone();
        r["result"][key] = value;
        bad.push(r);
    }
    for page in [
        json!({"items":[],"next_index":0}),
        json!({"items":["foo"],"next_index":2}),
        json!({"items":["foo","bar"],"next_index":2}),
        json!({"items":["foo","bar"]}),
        json!({"items":["bar","foo"],"next_index":null}),
        json!({"items":["foo",0],"next_index":null}),
        json!({"items":["foo","bar","baz"],"next_index":null}),
        json!({"items":["foo","bar"],"revision":"shifted","next_index":null}),
        json!({"items":[{"withheld":"not_paid"}],"next_index":1}),
        json!({"items":[{"id":"k0","error":"absent"}],"next_index":1}),
    ] {
        bad.push(response(1, page));
    }
    for reply in bad {
        let first = drive(&mut a, start.clone());
        assert!(a.request(&json!([69, first[1], reply])).is_err());
        assert!(a.request(&json!([69, first[1], ok])).is_err());
    }
    let first = drive(&mut a, start.clone());
    assert!(a.request(&json!([69, "wrong", ok])).is_err());
    assert!(a.request(&json!([69, first[1], ok])).is_err());
    drive(&mut a, start.clone());
    assert!(a.request(&start).is_err());
    drive(&mut a, start);
    assert_eq!(
        drive(&mut a, json!([69, first[1], ok])),
        json!([69, first[1], 2, null])
    );
}

#[test]
fn delivery_lookup_resolves_exact_scopes_and_streams_without_resending_profiles() {
    let mut a = Agent::open(None).unwrap();
    let doc: Value = serde_json::from_str(include_str!("../../src/checks/reads.json")).unwrap();
    let header = drive(&mut a, json!([70, []]));
    assert_eq!(header[1], doc["source"]);
    assert_eq!(header[2], doc["artifact"]);
    assert_eq!(header[5], 20);
    assert_eq!(doc["v"], 2);
    assert!(doc["artifact"][1].as_str().unwrap().starts_with("sha256:"));
    let mut keys = std::collections::BTreeSet::new();
    let mut pins = std::collections::BTreeSet::new();
    for row in doc["executed"].as_array().unwrap() {
        let scope = &row[0];
        assert!(keys.insert(scope.to_string()));
        let found = drive(&mut a, json!([70, scope]));
        assert_eq!(found[1], header[1][1]);
        assert_eq!(found[2], *scope);
        assert_eq!(found[4], row[3]);
        assert_eq!(found[5], row[4]);
        assert_eq!(
            task(&mut a, json!(["run", "delivery_lookup", [scope]]))["data"],
            json!([found])
        );
        if row[1] != 3 || row[5] != true {
            assert!(found[6].is_null());
            continue;
        }
        let host = &found[6];
        assert!(pins.insert(host[3].clone().to_string()));
        let profile = &doc["profiles"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["pin"] == host[3])
            .unwrap()["profile"];
        let n = scope[2].as_u64().unwrap() as usize;
        let manifest = (0..n)
            .map(|i| {
                json!([
                    format!("id{i}"),
                    format!("{:064x}", if scope[4] == true { 0 } else { i }),
                    scope[3]
                ])
            })
            .collect::<Vec<_>>();
        let begin = |host: &Value, payload: &Value| json!([69, host, payload, manifest]);
        let mut other = host.clone();
        other[0] = json!("0".repeat(64));
        assert!(a.request(&begin(&other, &Value::Null)).is_err());
        other[3] = json!("1".repeat(64));
        assert!(a.request(&begin(&other, &Value::Null)).is_err());
        let mut x = Agent::open(None).unwrap();
        let mut y = Agent::open(None).unwrap();
        let compact = drive(&mut x, begin(host, &Value::Null));
        assert_eq!(compact, drive(&mut y, begin(host, profile)));
        assert_eq!(compact[3]["params"]["name"], "reads");
    }
    assert_eq!(keys.len(), 20);
    assert_eq!(pins.len(), doc["profiles"].as_array().unwrap().len());
    for query in [
        json!([]),
        json!(["--buyer", true, 7, 7, false]),
        json!(["--buyer", 1, 256, 7, false]),
        json!(["--seller", true, 256, 7, false]),
    ] {
        if query.as_array().unwrap().is_empty() {
            assert_eq!(drive(&mut a, json!([70, query])), header);
        } else {
            assert!(a.request(&json!([70, query])).is_err());
        }
    }
}
