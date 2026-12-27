fn external_frame(signal: Value) -> Value {
    json!([65, 6, ["ab".repeat(32), "cd".repeat(32)], 7, signal])
}

#[test]
fn external_increase_requotes_without_raising_the_ceiling() {
    let mut a = Agent::open(None).unwrap();
    let signal = json!({"increased":2,"decreased":1,"unchanged":1,"net_saved":0,
        "first":[["n",15,14,7,14],["swap",15,15,7,15],["off",15,14,15,0],["own",5,4,0,0]]});
    let request = external_frame(signal);
    let out = drive(&mut a, request.clone());
    assert_eq!(out[3], json!([[2, 1, 1], 0, 0, 0]));
    assert_eq!(out[4], 8);
    assert_eq!(out[5], 7);
    assert_eq!(
        out[6],
        json!([65, 3, request[2][0], ["n", "swap", "off", "own"]])
    );
    assert_eq!(drive(&mut a, out[6].clone())[7], json!([4, 4]));
    assert_eq!(&out.as_array().unwrap()[7..], &[false, false]);
    for (offset, replacement) in [
        (2, json!(["ab".repeat(32), "ee".repeat(32)])),
        (3, json!(0)),
        (3, json!(15)),
    ] {
        let mut changed = request.clone();
        changed[offset] = replacement;
        let new = drive(&mut a, changed.clone());
        assert_ne!(new[2], out[2]);
        assert_eq!(new[5], changed[3]);
    }
    let node = drive(
        &mut a,
        json!([56, ["show", "wtn-zyme#external_listed"], 2048]),
    );
    assert_eq!(node[1]["data"][0][0], 1333);
    assert_eq!(node[1]["data"][1]["dispatch"], false);
    assert_eq!(node[1]["data"][1]["authority"], json!([]));
}

#[test]
fn external_partial_unknown_or_absent_never_returns_a_partial_plan() {
    let mut a = Agent::open(None).unwrap();
    let cases = vec![
        (Value::Null, 1),
        (
            json!({"unknown":1,"increased":0,"decreased":0,"unchanged":0,"net_saved":0,"first":[]}),
            2,
        ),
        (
            json!({"unknown":2,"increased":1,"decreased":0,"unchanged":0,"net_saved":-7,"first":[["n",15,14,7,14]]}),
            10,
        ),
    ];
    for (signal, flags) in cases {
        let out = drive(&mut a, external_frame(signal));
        assert_eq!(out[4], flags);
        assert_eq!(
            &out.as_array().unwrap()[5..],
            json!([7, null, false, false]).as_array().unwrap()
        );
    }
    let first = (0..50)
        .map(|i| json!([format!("n{i}"), 15, 14, 14, 0]))
        .collect::<Vec<_>>();
    let mut batch = external_frame(
        json!({"increased":1,"decreased":50,"unchanged":0,"net_saved":699,"first":first}),
    );
    let out = drive(&mut a, batch.clone());
    assert_eq!(out[3], json!([[1, 50, 0], 699, 0, 1]));
    assert_eq!(out[4], 12);
    assert!(out[6].is_null());
    batch[4]["net_saved"] = json!(700);
    assert!(a.request(&batch).is_err());
}

#[test]
fn external_rejects_inconsistent_ownership_counts_and_budget() {
    let mut a = Agent::open(None).unwrap();
    let template = external_frame(
        json!({"increased":1,"decreased":0,"unchanged":0,"net_saved":-7,"first":[["n",15,14,7,14]]}),
    );
    for (key, value) in [
        ("increased", json!(0)),
        ("decreased", json!(1)),
        ("unchanged", json!(u64::MAX)),
        ("net_saved", json!(7)),
        ("unknown", json!(false)),
        ("buy", json!(false)),
        ("first", json!([["n", 15, 13, 7, 14]])),
        ("first", json!([["n", 7, 14, 7, 14]])),
        ("first", json!([["-", 15, 14, 7, 14]])),
        ("first", json!([["n", 15, 14, 7, null]])),
        ("first", json!([["n", 15, 14, 7, 14], ["n", 15, 14, 7, 14]])),
    ] {
        let mut request = template.clone();
        request[4][key] = value;
        assert!(a.request(&request).is_err(), "{request}");
    }
    for cap in [
        json!(-1),
        json!(1000000001),
        Value::Null,
        json!(false),
        json!(0.1),
    ] {
        let mut request = template.clone();
        request[3] = cap;
        assert!(a.request(&request).is_err());
    }
    let mut bad = template;
    bad[2][1] = json!("zz".repeat(32));
    assert!(a.request(&bad).is_err());
}
