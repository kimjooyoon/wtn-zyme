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
fn sparse_and_ordered_reads_agree_on_the_two_committed_snapshots() {
    let spec: Value = serde_json::from_slice(lifecycle::HISTORY).unwrap();
    for (part, step, expected) in [(0, 0, 4096), (1, 10, 1024)] {
        let case = Episode::new(part).unwrap();
        let pin = |i: usize| corpus::digest(&case.unit.words[i]).unwrap();
        let batch =
            wtn_zyme::book::fused::events::Batch::open(&case.unit.frame, &pin(0), &pin(1), &pin(2))
                .unwrap();
        let row = &spec["history"][step];
        let day = row[0].as_u64().unwrap();
        let ids = row[2].as_array().unwrap();
        let mut reads = vec![];
        let out = batch
            .reads
            .render_snapshot(
                day,
                || Some(ids.len() as u64),
                |i| {
                    reads.push(i);
                    let state = ids.get(usize::from(i))?.as_u64()?;
                    spec["states"][state as usize].as_str()
                },
            )
            .unwrap();
        assert_eq!(batch.reads.shape()[1], expected);
        assert_eq!(reads, [0, 1, 2, 3, 4, 5, 6, 7]);
        assert_eq!(out, case.task.answers);
    }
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
