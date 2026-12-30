use super::*;

fn fixture(candidate: [u64; 2]) -> (Value, Value, Value) {
    let a = hash(b"wtn");
    let b = hash(b"bridge");
    let bins = json!([a, b]);
    let basis = json!([1, 2, 3]);
    let original = hash(&[BASE, EDIT].concat());
    let oracle = json!(["wtn.add+snapshot", a, original, WIDTH, 100, a]);
    let pins = json!([b, b, b, b]);
    let old = (0..PAIRS as u64)
        .map(|i| [i, i % 2, 1_000_000, 4096, 10_000, 1024])
        .collect();
    let facts = Evidence {
        oracle,
        pins,
        rows: old,
        wire: [EDIT.len() + WIDTH * REQUEST.len(), 87],
    };
    let mut c = replies::report(1, facts, 3, vec![[300, 100]; PAIRS]).unwrap();
    c["basis"] = basis.clone();
    let mut v = report(c, [4, 5, 6, 7], 256, vec![candidate; PAIRS]).unwrap();
    v["basis"] = basis.clone();
    (v, bins, basis)
}

#[test]
fn selection_needs_both_controls_and_verified_binding() {
    let (v, bins, basis) = fixture([1000, 4]);
    let ok = |v: &Value| validate(v, 1, &bins, &basis, &Value::Null);
    ok(&v).unwrap();
    assert_eq!(v["candidate"], 154);
    assert_eq!(v["measure"]["speed_1000x"], true);
    assert_eq!(v["measure"]["memory_1000x"], true);
    assert_eq!(v["promote"], false);
    for (path, value) in [
        ("/tag", json!("ab".repeat(32))),
        ("/control/pins/3", json!(hash(b"other"))),
        ("/control/samples/0/4", json!(1)),
        ("/control/basis/0", json!(2)),
        ("/basis/2", json!(4)),
        ("/control/recovery/settled", json!(true)),
        ("/samples/0/1", json!(0)),
        ("/samples/30/0", json!(1001)),
        ("/refused/1", json!("unchecked")),
        ("/atomic", json!("all")),
        ("/candidate", json!(131)),
        ("/authority", json!([154])),
        ("/retry", json!(true)),
        ("/dispatch", json!(true)),
        ("/promote", json!(true)),
        ("/measure/131/eligible", json!(false)),
        ("/prepare/3", json!(0)),
    ] {
        let mut bad = v.clone();
        *bad.pointer_mut(path).unwrap() = value;
        assert!(ok(&bad).is_err(), "{path}");
    }
    assert!(validate(&v, 1, &json!([bins[1], bins[0]]), &basis, &Value::Null).is_err());
    assert!(validate(&v, 2, &bins, &basis, &Value::Null).is_err());
    for sample in [[20_000, 4], [10, 1025]] {
        let (bad, _, _) = fixture(sample);
        ok(&bad).unwrap();
        assert_eq!(bad["measure"]["wtn"]["eligible"], true);
        assert_eq!(bad["measure"]["131"]["eligible"], false);
        assert!(bad["candidate"].is_null());
        assert_eq!(bad["measure"]["eligible"], false);
    }
}

#[test]
fn observation_required_only_on_its_graph_and_rederived_from_control() {
    let (mut v, bins, basis) = fixture([1000, 4]);
    let mut graph = json!({"files":{}});
    graph["files"][OBSERVE] = json!(1);
    let verify = |v: &Value| validate(v, 1, &bins, &basis, &graph);
    assert!(verify(&v).is_err());
    let pin = hash(b"bridge");
    let row = json!([64, 155, pin, 0, 1, 100, 100, 100, null, false]);
    v["observation"] = evidence(row.clone(), 1).unwrap();
    verify(&v).unwrap();
    assert_eq!(v["observation"]["report_B"], row.to_string().len() + 1);
    assert!(validate(&v, 1, &bins, &basis, &Value::Null).is_err());
    for (field, value) in [
        ("report/2", json!(hash(b"wrong"))),
        ("report/3", json!(1)),
        ("report/4", json!(0)),
        ("report/6", json!(99)),
        ("report/8", json!(2120)),
        ("report/9", json!(true)),
        ("arms", json!([154])),
        ("report_B", json!(0)),
        ("records_B", json!(136)),
        ("samples_per_arm", json!(1)),
        ("reply_B", json!(101)),
        ("settled", json!(true)),
        ("authority", json!([1])),
        ("retry", json!(true)),
        ("child_time_includes_check", json!(true)),
    ] {
        let mut bad = v.clone();
        *bad["observation"]
            .pointer_mut(&format!("/{field}"))
            .unwrap() = value;
        assert!(verify(&bad).is_err(), "{field}");
    }
}
