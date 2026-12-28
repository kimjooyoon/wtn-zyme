use super::*;
fn valid() -> Value {
    let c = Corpus::new().unwrap();
    let costs: Vec<_> = c
        .tasks
        .iter()
        .map(|p| {
            let n = p.task.answers.len();
            [[n * 3, n * 2], [n, n]]
        })
        .collect();
    let pair: Vec<_> = (0..PAIRS).map(|i| [i, i % 2, 4000, 8000, 1, 2]).collect();
    json!([c.header(), "a".repeat(64), costs, [pair, pair]])
}

#[test]
fn both_parts_and_every_layout_must_pass() {
    let mut raw = valid();
    let v = replay(&raw).unwrap();
    assert_eq!(v[0][2]["selected"], 112);
    assert_eq!(v[0][2]["speed_1000x"], true);
    assert_eq!(v[0][2]["dispatch"], false);
    assert!(
        v.iter()
            .all(|row| serde_json::to_vec(row).unwrap().len() <= 512)
    );
    raw[3][1][30][5] = json!(3);
    let v = replay(&raw).unwrap();
    assert!(v[0][2]["selected"].is_null());
    assert_eq!(v[0][2]["decision"], "holdout");
    assert_eq!(v[0][2]["memory_1000x"], false);
    for (ptr, bad) in [
        ("/0/1", Value::Null),
        ("/0/2", Value::Null),
        ("/0/5", Value::Null),
        ("/1", json!("bad")),
        ("/2/1/1/0", json!(4194304)),
        ("/2/2/1/1", json!(1)),
        ("/2/0", Value::Null),
        ("/3/0/30/1", json!(1)),
        ("/3/1", json!([])),
    ] {
        let mut invalid = raw.clone();
        *invalid.pointer_mut(ptr).unwrap() = bad;
        assert!(replay(&invalid).is_err(), "{ptr}");
    }
}
