#[test]
fn recover_reward_is_scoped_to_observed_transfer_terms() {
    let mut agent = Agent::open(None).unwrap();
    let scope: Value = serde_json::from_str(include_str!("../../proof/ledger/scope.json")).unwrap();
    let proof = &scope["kernel"]["transfer"];
    let expected = json!({"claim":format!("demand-{}", "1".repeat(64)), "phase":"given",
        "payer":"pool","by":"mina","amount":100});
    let mut observed = expected.clone();
    observed["today"] = json!(2);
    let mut other = expected.clone();
    other["amount"] = json!(200);
    let revision = "ab".repeat(32);
    let page = json!({"revision":revision,"items":[observed,{"error":"missing"},observed]});
    let check = |a: &mut Agent, args: Value| {
        let out = task(a, json!(["run", "recover_reward", args]));
        let report = &out["data"][0];
        assert_eq!(
            *report,
            json!({"terms":report["terms"],"retry":false,"dispatch":false,"attribution":null}),
            "{out}"
        );
        report["terms"].clone()
    };
    let checked = [
        json!([true, expected, observed]),
        json!([true, other, observed]),
        json!([false, expected, observed]),
        json!([true,expected,{"isError":true}]),
        json!([true, [expected, expected, other], page]),
    ]
    .map(|args| check(&mut agent, args));
    assert_eq!(json!(checked), proof["sample"]);
    assert_eq!(
        json!(checked),
        json!([[0], [16], [null], [null], [0, null, 16]])
    );
    for i in 0..32 {
        let mut row = observed.clone();
        for (j, field) in proof["terms"].as_array().unwrap().iter().enumerate() {
            if (i & (1 << j)) != 0 {
                row[field.as_str().unwrap()] =
                    json!(["other", "paid", "backup", "bee", 200])[j].clone();
            }
        }
        assert_eq!(check(&mut agent, json!([true, expected, row])), json!([i]));
    }
    for name in ["payer", "by", "phase", "amount", "claim"] {
        let mut row = expected.clone();
        row.as_object_mut().unwrap().remove(name);
        assert_eq!(
            check(&mut agent, json!([true, expected, row])),
            json!([null])
        );
        assert_eq!(
            check(&mut agent, json!([true, row, observed])),
            json!([null])
        );
    }
    for (field, v) in [
        ("isError", json!(true)),
        ("error", json!(null)),
        ("amount", json!("100")),
        ("by", json!("")),
    ] {
        let mut row = observed.clone();
        row[field] = v;
        assert_eq!(
            check(&mut agent, json!([true, expected, row])),
            json!([null])
        );
    }
    for market in [json!(1), json!("true"), Value::Null, json!(false)] {
        assert_eq!(
            check(&mut agent, json!([market, expected, observed])),
            json!([null])
        );
    }
    for (key, value) in [
        ("revision", json!("latest")),
        ("next_index", json!(2)),
        ("items", json!([observed])),
        ("error", json!("stale")),
    ] {
        let mut malformed = page.clone();
        malformed[key] = value;
        assert_eq!(
            check(
                &mut agent,
                json!([true, [expected, expected, other], malformed])
            ),
            json!([null, null, null])
        );
    }
    for (key, val) in [
        ("claim", json!("demand-xx")),
        ("by", json!("pool")),
        ("payer", json!("a/b")),
        ("amount", json!(1)),
        ("amount", json!(1_000_000_001)),
        ("phase", json!("paid")),
        ("review_id", json!("other")),
    ] {
        let mut altered = expected.clone();
        altered[key] = val;
        assert_eq!(
            check(&mut agent, json!([true, altered, altered])),
            json!([null])
        );
    }
    let batch = vec![expected.clone(); 256];
    assert_eq!(
        check(
            &mut agent,
            json!([true,batch,{"revision":revision,"items":batch}])
        ),
        json!(vec![0; 256])
    );
    for rows in [vec![], vec![expected; 257]] {
        let args = json!(["run", "recover_reward", [true, rows, page]]);
        let fault = drive(&mut agent, json!([63, args]));
        assert_eq!(fault[1]["fault"], "limit");
        assert!(fault[1].get("data").is_none());
    }
}
