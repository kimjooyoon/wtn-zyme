use super::*;

pub(super) fn fixture() -> Value {
    let mut rows = vec![];
    for part in 0..2 {
        let e = Episode::new(part).unwrap();
        let pairs: Vec<Sample> = (0..PAIRS)
            .map(|i| (i, i % 2, [[5000, 4000], [7000, 6000], [10, 5]]))
            .collect();
        rows.push(json!([e.id, e.unit.msr, pairs]));
    }
    json!([hash(PROOF.1), corpus::controls(None).unwrap().0, rows])
}

#[test]
fn every_target_verb_has_a_committed_example_and_the_result_is_not_authority() {
    let mut raw = fixture();
    assert_eq!(raw[1][4], 524287);
    let rows = replay(&raw).unwrap();
    assert!(
        rows.iter()
            .all(|r| serde_json::to_vec(r).unwrap().len() < 512)
    );
    let pick = &rows[0][2];
    assert_eq!(pick["selected"], 114);
    assert_eq!(pick["speed_1000x"], true);
    assert_eq!(pick["memory_1000x"], true);
    assert_eq!(pick["authority"], json!([]));
    for key in ["dispatch", "promote", "retry"] {
        assert_eq!(pick[key], false);
    }
    raw[2][1][2][0][2][2][1] = 6001.into();
    let hold = replay(&raw).unwrap();
    assert_eq!(hold[0][2]["decision"], "holdout");
    assert!(hold[0][2]["selected"].is_null());
    assert_eq!(hold[0][2]["speed_1000x"], false);
}

#[test]
fn order_identity_resource_and_proof_cannot_be_substituted() {
    let source = fixture();
    for (path, value) in [
        ("/0", json!("model")),
        ("/1/4", json!(3)),
        ("/1/5", json!("trace")),
        ("/2/0/0", source[2][1][0].clone()),
        ("/2/1/1", json!(0)),
        ("/2/0/2/0/1", json!(1)),
        ("/2/1/2/2/2/0/0", json!(u64::MAX)),
        ("/2/1/2/2/2/0/1", json!(0)),
        ("/2/0/2/2/2/1/0", json!(0)),
        ("/2/0/2/2/2/2/0", json!(0)),
    ] {
        let mut raw = source.clone();
        *raw.pointer_mut(path).unwrap() = value;
        assert!(replay(&raw).is_err(), "{path}");
    }
    let mut raw = source;
    raw[2][0][2].as_array_mut().unwrap().pop();
    assert!(replay(&raw).is_err());
}
