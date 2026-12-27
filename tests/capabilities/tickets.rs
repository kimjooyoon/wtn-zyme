#[test]
fn first_review_ticket_is_bound_to_original_terms_scope_and_position() {
    let owner = host();
    let binding = json!([owner, "d".repeat(64)]);
    let offers = [
        "offer a mina 4 maker",
        "# unavailable",
        "offer b mina 5 maker",
    ];
    let q = quote(&offers, false);
    let scoped = quote(&offers, true);
    let mut invalid = q.clone();
    invalid[1]["offers"].as_array_mut().unwrap().remove(1);
    let other = json!(["commit_exact", ["a", "b"], 3]);
    let rows = json!([invalid, q, q, scoped, invalid, other, q, other, null]);
    let mut a = fresh();
    let schema = all(&mut a, json!(["show", "review_table"]));
    assert_eq!(schema[1]["wire"][0], 74);
    assert_eq!(schema[1]["dispatch"], false);
    let request = |max| json!([74, binding, rows, max]);
    let report = a.request(&request(0u64)).unwrap();
    assert!(report[6].is_null());
    assert_eq!(
        [report[2].as_u64(), report[3].as_u64(), report[4].as_u64()],
        [Some(9), Some(3), Some(6)]
    );
    let size = report[5].as_u64().unwrap();
    assert_eq!(a.request(&request(size - 1)).unwrap(), report);
    let output = a.request(&request(size)).unwrap();
    assert_eq!(output[1], report[1]);
    assert_eq!(serde_json::to_vec(&output[6]).unwrap().len() as u64, size);
    assert_eq!(output[6][1], json!([null, 0, 0, 1, null, 2, 0, 2, null]));
    assert_eq!(output[7], false);
    let owners = output[6][0].as_array().unwrap();
    let mut saved = Vec::new();
    for (j, i) in [1, 3, 5].into_iter().enumerate() {
        let input = &rows[i];
        let ticket = task("save_review", json!([owner, input]));
        assert_eq!(owners[j], json!([i, ticket]));
        saved.push(json!([input, ticket]));
    }
    let plan = a
        .request(&json!([
            72,
            binding,
            saved,
            [
                [0, lost()],
                [1, lost()],
                [0, lost()],
                [2, ["commit_exact", "unknown", null]]
            ]
        ]))
        .unwrap();
    assert_eq!(plan[3], json!([0, 1, 0, 2]));
    assert_eq!(
        plan[4],
        json!({"authority":[],"retry":false,"dispatch":false})
    );
    assert_eq!(plan[2][0]["name"], "receipts");
    assert_eq!(plan[2][2]["name"], "earnings");
    for (path, value) in [
        ("/1/1", json!("e".repeat(64))),
        ("/1/0/0", json!("f".repeat(64))),
        ("/1/0/1", json!("peer")),
        ("/2/0", Value::Null),
        ("/2/1", scoped),
    ] {
        let mut changed = request(size);
        *changed.pointer_mut(path).unwrap() = value;
        assert_ne!(a.request(&changed).unwrap()[1], report[1]);
    }
}

#[test]
fn table_is_not_a_payment_or_permission_and_cannot_cross_live_bindings() {
    use wtn_zyme::recovery::TicketTable;
    let b = json!([host(), "c".repeat(64)]);
    let bad = quote(&["offer x somebody 9 maker"], false);
    let q = quote(&["offer x mina 9 maker"], false);
    let list = [&bad, &q, &q, &bad];
    let t = TicketTable::compile(&b, &list).unwrap();
    let (tickets, slots) = t.rows(&b).unwrap();
    assert_eq!(tickets.len(), 1);
    assert_eq!(slots, &[None, Some(0), Some(0), None]);
    assert_eq!(tickets[0].0, 1);
    for changed in [
        json!([host(), "1".repeat(64)]),
        json!([["a".repeat(64), "peer"], b[1]]),
        Value::Null,
    ] {
        assert!(t.rows(&changed).is_none());
    }
    let mut a = fresh();
    let f = |rs: Value| json!([74, b, rs, 262144]);
    let miss = a.request(&f(json!([bad, bad]))).unwrap();
    assert_eq!(miss[6], json!([[], [null, null]]));
    for x in [
        f(json!([])),
        f(json!(vec![0; 4097])),
        f(json!(["a".repeat(262144)])),
        json!([74, [], [q], 0]),
        json!([74, b, [q], -1]),
        json!([74, b, [q], 1, false]),
    ] {
        assert!(a.request(&x).is_err());
    }
    let group = (0..257)
        .map(|i| json!(["commit_exact", [format!("id{i}")], 1]))
        .collect::<Vec<_>>();
    assert!(a.request(&f(json!(group))).is_err());
    let max = a.request(&f(json!(vec![0; 4096]))).unwrap();
    assert_eq!(max[2], 4096);
    assert_eq!(max[3], 0);
}
