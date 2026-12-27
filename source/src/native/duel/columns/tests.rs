use super::*;

#[test]
fn retained_batches_require_consistent_subjects_order_and_nonzero_resources() -> Result<()> {
    assert_eq!(ids(false, false, false, false).count(), 10);
    assert_eq!(ids(true, false, false, false).count(), 30);
    let delivery: Vec<_> = ids(true, true, false, false).collect();
    assert_eq!(delivery.len(), 50);
    assert_eq!(ids(true, true, true, false).count(), 70);
    assert_eq!(ids(true, true, true, true).count(), 90);
    let mut selected = std::collections::BTreeSet::new();
    for (id, _, _, _) in crate::plan::fixtures::column_cases() {
        assert!(crate::plan::catalog().items.contains_key(id));
        selected.insert(id);
    }
    assert_eq!(selected.len(), 90);
    assert!(delivery.iter().all(|k| selected.contains(k)));
    let costs = (0..PAIRS)
        .map(|i| [i, i % 2, 100, 300, 80, 270])
        .collect::<Vec<_>>();
    let mut batch = json!([[], costs]);
    assert_eq!(choice::assess(&points(&batch)?).unwrap()["eligible"], true);
    for (k, value) in [(0, 0), (1, 1), (2, 0), (3, 0), (4, 0), (5, 0)] {
        batch[1][30][k] = json!(value);
        assert!(choice::assess(&points(&batch)?).is_none());
        batch[1][30][k] = json!(costs[30][k]);
    }
    batch[1].as_array_mut().unwrap().pop();
    assert!(points(&batch).is_err());
    let mut bad = json!([hash(PROOF.1),{"source":"bad"},vec![batch;90]]);
    assert!(verify(&bad, &json!({"pins":[["wtn","bad"]]})).is_err());
    bad[2].as_array_mut().unwrap().pop();
    assert!(verify(&bad, &Value::Null).is_err());
    Ok(())
}
