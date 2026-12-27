#[test]
fn quote_slots_preserve_order_multiplicity_and_scope() {
    let mut a = Agent::open(None).unwrap();
    let plan = |x: Value| json!([65, 3, "ab".repeat(32), x]);
    for len in 1..=256 {
        let names = (0..len)
            .map(|i| format!("m.{}", (i * 31) % (len / 2 + 1)))
            .collect::<Vec<_>>();
        let p = drive(&mut a, plan(json!(names)));
        assert_eq!(p[6], false);
        let mut seen = std::collections::BTreeSet::new();
        for (i, name) in names.iter().enumerate() {
            let j = p[4][i].as_u64().unwrap() as usize;
            let first = p[3][j].as_u64().unwrap() as usize;
            assert_eq!(name, &names[first]);
            assert_eq!(seen.insert(name), first == i);
            assert_eq!(p[5][j], names.iter().filter(|v| *v == name).count());
        }
    }
    let keys = plan(json!((0..256).map(|i| i.to_string()).collect::<Vec<_>>()));
    assert_eq!(drive(&mut a, keys)[4][255], 255);
    assert_eq!(drive(&mut a, plan(json!(vec!["n"; 256])))[5][0], 256);
    for bad in [
        json!([]),
        json!(vec!["a"; 257]),
        json!(["n", ""]),
        json!(["-"]),
        json!(["a\nb"]),
        json!(["#n"]),
        json!(["a b"]),
        json!(["n", true]),
        json!(["a".repeat(101)]),
    ] {
        assert!(a.request(&plan(bad)).is_err());
    }
    let mut frame = plan(json!(["p-1", "p2", "p-1"]));
    let p = drive(&mut a, frame.clone());
    assert_eq!(
        task(&mut a, json!(["run", "quote_slots", [frame[2], frame[3]]]))["data"],
        json!([p[2], [3, 2]])
    );
    assert_eq!(
        task(&mut a, json!(["run", "quote_order", [frame[2], frame[3]]]))["data"],
        p[4]
    );
    assert_eq!(p[4], json!([0, 1, 0]));
    frame[2] = json!("cd".repeat(32));
    assert_ne!(p[2], drive(&mut a, frame)[2]);
}

#[test]
fn quote_series_is_bounded_and_compact_even_for_maximum_expansion() {
    let mut a = Agent::open(None).unwrap();
    let pair = json!(["a0".repeat(32), "b1".repeat(32)]);
    let frame = |s: Value| json!([65, 4, pair, s]);
    let req = frame(json!(["n", 0, 31, 256, 256]));
    let p = drive(&mut a, req.clone());
    assert_eq!(p[3], json!([256, 256, true]));
    assert_eq!(p[4], json!([1170, 162]));
    assert_eq!(
        task(&mut a, json!(["run", "quote_series", [pair, req[3]]]))["data"],
        json!([p[2], p[3], p[4]])
    );
    for span in [1, 2, 4, 127, 128, 255, 256, 257, 65536] {
        let req = frame(json!(["p", 9, 65535, span, 256]));
        let plan = drive(&mut a, req);
        let names = (0..256)
            .map(|i| format!("p{}", 9 + (i * 65535) % span))
            .collect::<Vec<_>>();
        let full = drive(&mut a, json!([65, 3, pair[0], names]));
        assert_eq!(plan[3][1], full[7][1]);
        assert_eq!(plan[4][0], names.join("\n").len() + 1);
    }
    let cap = frame(json!(["p".repeat(99), 0, 0, 1, 256]));
    assert_eq!(drive(&mut a, cap)[4][0], 25856);
    for bad in [
        json!([65, 4, [pair[0]], req[3]]),
        json!([65, 4, [pair[0], "ABCDEF".repeat(11)], req[3]]),
        json!([65, 4, [null, pair[1]], req[3]]),
        frame(json!(["p", 0, 1, 1, 257])),
        frame(json!(["p", 0, 1, 65537, 256])),
        frame(json!(["p", 0, 65536, 1, 1])),
        frame(json!(["p", 0, 1, 0, 1])),
        frame(json!(["p", 0, 1, 1, 0])),
        frame(json!(["p", u32::MAX, 1, 2, 2])),
        frame(json!(["\n", 0, 1, 1, 1])),
        frame(json!(["p".repeat(99), 9, 1, 2, 2])),
        frame(json!(["p", 0, true, 1, 1])),
        frame(json!(["p", 0, 0, 1, 1, 1])),
    ] {
        assert!(a.request(&bad).is_err());
    }
}

#[test]
fn quote_trace_links_only_prior_results_in_order_and_checks_native_digest() {
    let mut a = Agent::open(None).unwrap();
    let req = json!([65, 4, ["a0".repeat(32), "b1".repeat(32)], ["n", 0, 1, 4, 8]]);
    let packet = json!([100, "03".repeat(32)]);
    let seal = drive(&mut a, req.clone())[2].clone();
    let trace = json!([65, 1, seal, 8, "34ba", packet]);
    let frame = json!([65, 5, req, trace, packet]);
    let proof = drive(&mut a, frame.clone());
    assert_eq!(proof[3], json!([2, 1, 3, 2]));
    assert_eq!(
        proof[4],
        json!([
            [0, 0],
            [1, 0],
            [3, 2],
            [0, 3],
            [2, 0],
            [2, 1],
            [3, 6],
            [2, 3]
        ])
    );
    for (key, expected) in [
        ("quote_trace", json!([seal, proof[3]])),
        ("quote_path", proof[4].clone()),
    ] {
        assert_eq!(
            task(&mut a, json!(["run", key, [req, trace, packet]]))["data"],
            expected
        );
    }
    let exes = json!([[100, "01".repeat(32)], [96, "02".repeat(32)]]);
    let base = json!([vec![100; 20], vec![100; 5]]);
    let new = json!([vec![97; 20], vec![103; 5]]);
    let mut gate = json!([
        67,
        3,
        [req, seal, exes, [packet, packet], trace],
        [[base, new], [base, new]]
    ]);
    gate[3][1][1][0][0] = json!(96);
    assert_eq!(drive(&mut a, gate.clone())[2], 1);
    for (pointer, replacement) in [
        ("/2/2/0", json!("bc".repeat(32))),
        ("/2/2/1", json!("bc".repeat(32))),
        ("/2/3/2", json!(2)),
        ("/3/3", json!(9)),
        ("/3/4", json!("34BA")),
        ("/3/4", json!("34ba00")),
        ("/3/4", json!("35ba")),
        ("/3/4", json!("36ba")),
        ("/3/4", json!("34aa")),
        ("/3/4", json!("34bb")),
        ("/3/5/1", json!("ac".repeat(32))),
        ("/4/0", json!(101)),
    ] {
        let mut x = frame.clone();
        *x.pointer_mut(pointer).unwrap() = replacement;
        assert!(a.request(&x).is_err());
        if pointer.starts_with("/3/") {
            let mut bad = gate.clone();
            bad[2][4] = x[3].clone();
            assert!(a.request(&bad).is_err());
        }
    }
    gate[2].as_array_mut().unwrap().pop();
    assert!(a.request(&gate).is_err());
    let small = json!([65, 4, req[2], ["n", 0, 1, 3, 3]]);
    let small_seal = drive(&mut a, small.clone())[2].clone();
    for codes in ["04", "40", "ff"] {
        let forged = json!([65, 5, small, [65, 1, small_seal, 3, codes, packet], packet]);
        assert!(a.request(&forged).is_err());
    }
}

#[test]
fn quote_selector_replays_raw_samples_and_refuses_unbound_rows_or_regressions() {
    let mut a = Agent::open(None).unwrap();
    let req = json!([65, 3, "01".repeat(32), ["n"]]);
    let seal = drive(&mut a, req.clone())[2].clone();
    let exes = json!([[100, "02".repeat(32)], [97, "03".repeat(32)]]);
    let out = json!([104, "04".repeat(32)]);
    let base = json!([vec![100; 20], vec![100; 5]]);
    let new = json!([vec![97; 20], vec![103; 5]]);
    let mut frame = json!([
        67,
        3,
        [req, seal, exes, [out, out]],
        [[base, new], [base, new]]
    ]);
    assert!(a.request(&frame).is_err());
    frame[3][1][1][0][0] = json!(90);
    let decision = drive(&mut a, frame.clone());
    assert_eq!(
        task(&mut a, json!(["run", "quote_route", [frame[2], frame[3]]]))["data"],
        json!([decision])
    );
    assert_eq!(decision[2], 1);
    assert_eq!(decision[5][1][1], json!([97, 97, 103, 97]));
    assert_eq!(decision[6], false);
    for window in 0..2 {
        for field in 0..4 {
            let mut x = frame.clone();
            match field {
                0 => x[3][window][1][0] = json!(vec![98; 20]),
                1 => {
                    x[3][window][1][0][17] = json!(104);
                    x[3][window][1][0][18] = json!(104);
                }
                2 => x[3][window][1][1][1] = json!(104),
                _ => x[2][2][1][0] = json!(98),
            }
            assert_eq!(drive(&mut a, x)[2], 0);
        }
    }
    for (pointer, replacement) in [
        ("/2/0/3", json!(["m"])),
        ("/2/1", json!("ef".repeat(32))),
        ("/2/2/1/1", json!("02".repeat(32))),
        ("/2/3/0/0", json!(105)),
        ("/2/3/1/1", json!("05".repeat(32))),
        ("/3/1/1/0", json!(vec![3; 19])),
        ("/3/0/0/1/0", json!(0)),
        ("/3/1/0/0/0", json!(u64::MAX)),
    ] {
        let mut x = frame.clone();
        *x.pointer_mut(pointer).unwrap() = replacement;
        assert!(a.request(&x).is_err());
    }
}
