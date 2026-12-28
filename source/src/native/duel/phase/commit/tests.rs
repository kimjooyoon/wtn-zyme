use super::*;

fn data() -> Value {
    let series: Vec<_> = (0..PARTS.len())
        .map(|trial| {
            let case = Case::new(trial).unwrap();
            let samples: Vec<_> = (0..PAIRS)
                .map(|i| {
                    (
                        i,
                        i % scatter::ORDER.len(),
                        [[50000, 10000], [50000, 6000], [40, 8], [40, 5], [60, 9]],
                    )
                })
                .collect();
            json!([case.id, 15, 17, samples])
        })
        .collect();
    json!([hash(PROOF.1), lifecycle::verify(None).unwrap(), series])
}

#[test]
fn history_and_independent_holdout_gate_the_selected_path() {
    let mut raw = data();
    assert_eq!(raw[1][6], 10299);
    let rows = replay(&raw).unwrap();
    for r in &rows {
        assert!(serde_json::to_vec(r).unwrap().len() < 512);
    }
    assert_eq!(rows[0][2]["selected"], 113);
    assert_eq!(rows[0][2]["speed_1000x"], true);
    assert_eq!(rows[0][2]["memory_1000x"], true);
    assert_eq!(rows[0][2]["dispatch"], false);
    assert_eq!(rows[0][2]["retry"], false);
    raw[2][1][3][12][2][4][0] = 100001.into();
    let rows = replay(&raw).unwrap();
    assert!(rows[0][2]["selected"].is_null());
    assert_eq!(rows[0][2]["decision"], "holdout");
    assert_eq!(rows[0][2]["speed_1000x"], false);
    assert_eq!(rows[0][2]["memory_1000x"], false);
    raw[2][0][3][11][2][4][0] = 100001.into();
    let rows = replay(&raw).unwrap();
    assert_eq!(rows[0][2]["selected"], json!([72, 112]));
    assert_eq!(rows[0][2]["promote"], false);
}

#[test]
fn reject_relabelled_history_wrong_order_missing_process_or_sum_overflow() {
    let raw = data();
    for (path, v) in [
        ("/0", json!("other")),
        ("/1/1", json!(44)),
        ("/1/7", json!("trace")),
        ("/2/1/0", raw[2][0][0].clone()),
        ("/2/0/1", json!(0)),
        ("/2/1/3/1/1", json!(0)),
        ("/2/0/3/0/2/2/1", json!(0)),
        ("/2/0/3/0/2/2/0", json!(u64::MAX)),
        ("/2/1/3/0/2/0/0", json!(u64::MAX)),
    ] {
        let mut changed = raw.clone();
        *changed.pointer_mut(path).unwrap() = v;
        assert!(replay(&changed).is_err(), "{path}");
    }
    let mut short = raw;
    short[2][0][3].as_array_mut().unwrap().pop();
    assert!(replay(&short).is_err());
}
