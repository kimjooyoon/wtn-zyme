fn effect_row(probe: &Value, reply: &Value, n: usize) -> Value {
    let r = &reply[4][n];
    let mut fields = vec![
        r[0].clone(),
        probe[2][2].clone(),
        r[1].clone(),
        probe[3].clone(),
    ];
    fields.extend(reply[3].as_array().unwrap().iter().cloned());
    Value::Array(fields)
}

#[test]
fn commit_effects_discovery_task_cannot_grant_or_reuse_authority() {
    let mut a = fresh();
    let graph = all(&mut a, json!(["show", "commit_effects"]));
    assert_eq!(graph[0][0], 2070);
    let mut probe = graph[2]["example"].clone();
    let reply = a.request(&probe).unwrap();
    assert_eq!(reply[0], 64);
    assert_eq!(reply[1], 147);
    assert!(reply[2].is_null());
    assert_eq!(reply[3], json!([131074, 2, 17, 1, 0, 8, 12, 1152]));
    assert!(reply[4][0][3].is_null() && reply[4][1][3].is_null());
    assert_eq!(reply[5], false);
    let task=a.tool(&json!({"call":"task","args":["run","commit_effects",&probe.as_array().unwrap()[2..]],"tokens":512,"remaining":4096}));
    assert_eq!(task["data"], json!([reply]));
    let old = effect_row(&probe, &reply, 0);
    let new = effect_row(&probe, &reply, 1);
    for (rows, choice, masks) in [
        (json!([]), Value::Null, [2048, 2048]),
        (json!([old]), json!(128), [0, 2048]),
        (json!([new]), json!(131), [2048, 0]),
        (json!([new, old]), json!(131), [0, 0]),
    ] {
        probe[4] = rows;
        let found = a.request(&probe).unwrap();
        assert_eq!(found[2], choice);
        assert_eq!(found[4][0][3], masks[0]);
        assert_eq!(found[4][1][3], masks[1]);
        assert_eq!(found[5], false);
    }
    let mut bad = new.clone();
    bad[2] = old[2].clone();
    probe[4] = json!([bad]);
    let held = a.request(&probe).unwrap();
    assert!(held[2].is_null());
    assert_eq!(held[4][1][3], 2);
    probe[4] = json!([old, bad]);
    assert_eq!(a.request(&probe).unwrap()[2], 128);
    for invalid in [
        json!([new, new]),
        json!([old, old, new]),
        json!([[]]),
        json!([{}]),
        json!([true]),
        json!([[114]]),
        json!(true),
    ] {
        probe[4] = invalid;
        assert!(a.request(&probe).is_err());
    }
    for (k, bad) in [
        (4, json!(524288)),
        (5, json!(4097)),
        (6, json!(1048577)),
        (7, json!(32)),
        (8, json!(9)),
        (9, json!(65536)),
        (10, json!(33554433)),
        (11, json!(393217)),
        (5, json!(0)),
        (7, json!("1")),
    ] {
        probe[4] = json!([new]);
        probe[4][0][k] = bad;
        assert!(a.request(&probe).is_err());
    }
    probe[4] = Value::Null;
    let mut raw = probe.clone();
    raw[2][7] = json!(1);
    assert!(a.request(&raw).is_err());
    raw = probe.clone();
    raw[2][1] = json!(147);
    assert!(a.request(&raw).is_err());
    probe[3] = json!("00".repeat(32));
    assert_eq!(a.request(&probe), Err((18, 0)));
}

#[test]
fn commit_effects_preserves_every_ordered_window_and_the_exact_recovery_key() {
    let mut a = fresh();
    let mut probe = all(&mut a, json!(["show", 2070]))[2]["example"].clone();
    let edges = [0, 1, 3, 32767, 32768, 65534, 65535];
    let mut cases = vec![
        json!([[0, 1, 0, 1024]]),
        json!([[0, 32768, 1, 1024]]),
        json!([[32768, 32768, -1, 1024]]),
        json!([[7, 3], [3, 5], [7, 3], [1, 9]]),
        json!([[65535, 1, -65535, 2]]),
        json!([[0, 1], [1, 2]].repeat(512)),
    ];
    for i in edges {
        for j in edges {
            for k in edges {
                cases.push(json!([[i, 1], [j, 1], [k, 1]]));
            }
        }
    }
    for spec in cases {
        probe[2][6] = spec;
        let report = a
            .request(&probe)
            .unwrap_or_else(|e| panic!("{e:?} {}", probe[2][6]));
        let keys: [Value; 2] = std::array::from_fn(|i| {
            let mut q = probe[2].clone();
            let route = &report[4][i];
            q[1] = route[0].clone();
            let header = a.request(&q).unwrap();
            assert_eq!(header[1][3], route[1]);
            assert_eq!(header[2][4], route[2]);
            assert_eq!(header[2][2], report[3][6]);
            assert_eq!(header[2][5][4], report[3][7]);
            let ticket = a.request(&json!([64, 117, 0, probe[3], q])).unwrap();
            assert_eq!(ticket[3][2][0][3], route[1]);
            ticket[2].clone()
        });
        assert_ne!(keys[0], keys[1]);
    }
}

#[test]
fn commit_effects_single_judgment_includes_receipt_but_never_opt_in_fault_details() {
    use sha2::{Digest, Sha256};
    let mut a = fresh();
    for (id, word) in [(15, "clear"), (16, "refute")] {
        for n in [1, 2] {
            let mut code = vec![json!([0, 2, [99]]), json!([0, 1, [106]])];
            for _ in 0..n {
                code.push(json!([5, id, [0, 1]]));
            }
            let src = json!([2, code]);
            let key = a.request(&json!([45, src])).unwrap();
            let digest = hex::encode(Sha256::digest(format!("{word} c j\n").repeat(n)));
            let req = json!([
                64,
                114,
                "11".repeat(32),
                key[1],
                src,
                [],
                3,
                [[3, -1, 3, 1]],
                0
            ]);
            let response = a.request(&json!([64, 147, req, digest, null])).unwrap();
            assert_eq!(response[3][3], if n == 1 { 11 } else { 3 });
        }
    }
}
