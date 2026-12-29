#[test]
fn original_positions_restore_the_first_eligible_read_only() {
    use wtn_zyme::recovery::ReadPlan;
    let mut a = fresh();
    let info = all(&mut a, json!(["show", "restore_reads"]));
    assert_eq!(info[1]["wire"][0], 75);
    assert_eq!(info[2]["authority"], json!([]));
    let b = json!([host(), "d".repeat(64)]);
    let q = quote(&["offer x mina 9 maker"], true);
    let m = json!(["commit_exact", ["x"], 3]);
    let obs = json!(["commit_exact","after_commit",{"status":"durability_uncertain"}]);
    let approvals = json!([q, null, m, q, m, null]);
    let compact = a.request(&json!([74, b, approvals, 0])).unwrap();
    assert!(compact[6].is_null());
    let saved = &compact[1];
    let events = json!([
        [0, lost(), []],
        [5, lost()],
        [4, obs],
        [3, lost()],
        [1, lost()],
        [2, obs, []],
        [0, lost()],
        [3, obs]
    ]);
    let request = json!([75, b, saved, approvals, events]);
    let mut packed = request.clone();
    packed[3] = json!({"rows":[q, null, m],"order":[0,1,2,0,2,1]});
    assert_eq!(a.request(&packed).unwrap(), a.request(&request).unwrap());
    for bad in [
        json!({"rows":[null,q,m],"order":[1,0,2,1,2,0]}),
        json!({"rows":[q,null,m,0],"order":[0,1,2,0,2,1]}),
        json!({"rows":[q,null,m],"order":[0,1,2,0,2,1],"more":true}),
        json!({"rows":[q,null,m],"order":[0,1,2,0,2,3]}),
        json!({"rows":[q,null,m],"order":[0,1,2,0,2,0]}),
        json!({"rows":[q,null,m],"order":[0,1,2,0,2,-1]}),
        json!({"rows":["x".repeat(1<<15)],"order":vec![0;9]}),
    ] {
        packed[3] = bad;
        assert!(a.request(&packed).is_err());
    }
    assert_eq!(a.request(&packed).unwrap_err().0, 4);
    let expected = a
        .request(&json!([
            72,
            b,
            [
                [m, task("save_review", json!([host(), m]))],
                [q, task("save_review", json!([host(), q]))],
                [null, null]
            ],
            [
                [1, lost(), []],
                [2, lost()],
                [0, obs],
                [1, lost()],
                [2, lost()],
                [0, obs, []],
                [1, lost()],
                [1, obs]
            ]
        ]))
        .unwrap();
    assert_eq!(a.request(&request).unwrap(), expected);
    assert_eq!(expected[2][0]["name"], "earnings");
    assert_eq!(expected[2][1]["name"], "receipts");
    assert_eq!(expected[3], json!([null, null, 0, 1, null, null, 1, null]));
    let plan = ReadPlan::restore(&b, saved, &approvals, &events).unwrap();
    let live = json!([host(), "e".repeat(64)]);
    assert!(plan.reads(&live).is_none());
    let reads = plan.reads(&b).unwrap();
    let page = json!({"revision":b[1]});
    let stale = json!({"revision":live[1]});
    let mut pages = vec![(&reads[0], &page), (&reads[1], &page)];
    assert_eq!(json!(plan.route(&b, &pages)), expected[3]);
    pages.swap(0, 1);
    assert!(plan.route(&b, &pages).is_none());
    pages.swap(1, 0);
    pages[0].1 = &stale;
    assert!(plan.route(&b, &pages).is_none());
    for (path, value) in [
        ("/1", live),
        ("/1/0/0", json!("b".repeat(64))),
        ("/1/0/1", json!("peer")),
        ("/2", json!("f".repeat(64))),
        ("/2", Value::Null),
        ("/3/3", m),
        ("/3/1", json!(false)),
        ("/3/4/2", json!(4)),
        ("/4/0/0", json!(6)),
        ("/4/0/0", json!(-1)),
        ("/4/1", json!([5, lost(), false])),
        ("/4/1", json!([5, lost(), [], null])),
        ("/4/0/2", json!(vec![0; 257])),
        ("/4", json!([])),
        ("/4", json!(vec![json!([0, lost()]); 4097])),
        ("/4/0/1", json!("x".repeat(1 << 18))),
    ] {
        let mut changed = request.clone();
        *changed.pointer_mut(path).unwrap() = value;
        assert!(a.request(&changed).is_err(), "{path}");
    }
    assert!(
        a.request(&json!([75, b, saved, approvals, events, false]))
            .is_err()
    );
}

#[test]
fn restore_matches_unshared_decisions_on_all_short_mixed_sequences() {
    let mut a = fresh();
    let b = json!([host(), "d".repeat(64)]);
    let q = quote(&["offer x mina 9 maker"], false);
    let mut alias = q.clone();
    alias[1]["extra"] = json!(7);
    let m = json!(["commit_exact", ["x"], 3]);
    let rows = json!([q, alias, m, null, q]);
    let report = a.request(&json!([74, b, rows, 0])).unwrap();
    assert_eq!(report[3], 3);
    let read = task(
        "recover_read",
        json!([host(), q, task("save_review", json!([host(), q])), lost()]),
    )["read"]
        .clone();
    let maker = json!(["commit_exact", "unknown", null]);
    let earn = task(
        "recover_read",
        json!([host(), m, task("save_review", json!([host(), m])), maker]),
    )["read"]
        .clone();
    let data = [
        (json!([0, lost()]), Some(&read)),
        (json!([1, lost(), [read]]), Some(&read)),
        (json!([0, lost(), [earn]]), None),
        (json!([4, lost()]), Some(&read)),
        (json!([2, maker]), Some(&earn)),
        (json!([2, maker, []]), None),
        (json!([3, lost()]), None),
        (json!([4,["buy","after_commit",{"outcome":"paid"}]]), None),
    ];
    for mut n in 0..data.len().pow(3) {
        let mut events = Vec::new();
        let mut calls = Vec::new();
        let mut slots = Vec::new();
        for _ in 0..3 {
            let (event, read) = &data[n % data.len()];
            n /= data.len();
            events.push(event);
            slots.push(read.map(|r| {
                if !calls.contains(&r) {
                    calls.push(r);
                }
                calls.iter().position(|v| *v == r).unwrap()
            }));
        }
        let out = a.request(&json!([75, b, report[1], rows, events])).unwrap();
        assert_eq!(
            out,
            json!([72,b,calls,slots,{"authority":[],"dispatch":false,"retry":false}])
        );
    }
}

#[test]
fn restore_bounds_include_invalid_rows_without_fabricating_a_source() {
    let mut a = fresh();
    let b = json!([host(), "d".repeat(64)]);
    let mut rows = vec![Value::Null; 4096];
    let mut events = (0..4096)
        .rev()
        .map(|i| json!([i, lost()]))
        .collect::<Vec<_>>();
    let saved = a.request(&json!([74, b, rows, 0])).unwrap();
    let plan = a.request(&json!([75, b, saved[1], rows, events])).unwrap();
    assert_eq!(plan[2], json!([]));
    assert_eq!(plan[3], json!(rows));
    for (i, row) in rows.iter_mut().take(256).enumerate() {
        *row = json!(["commit_exact", [format!("id{i}")], 1]);
        events[4095 - i][1] = json!(["commit_exact", "after_append", null]);
    }
    let saved = a.request(&json!([74, b, rows, 0])).unwrap();
    let plan = a.request(&json!([75, b, saved[1], rows, events])).unwrap();
    assert_eq!(plan[2].as_array().unwrap().len(), 256);
    assert_eq!(plan[3][4095], 255);
    rows[256] = json!(["commit_exact", ["more"], 1]);
    assert!(a.request(&json!([75, b, saved[1], rows, events])).is_err());
}
