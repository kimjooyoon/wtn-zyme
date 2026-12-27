use super::*;

fn wire(v: &Value) -> Vec<u8> {
    serde_json::to_vec(v).unwrap()
}

#[test]
fn streamed_rows_commit_only_on_a_complete_matching_budget() {
    let mut agent = fresh();
    let set = json!(vec![
        json!([
            "body_mode",
            [["2025-11-25", true], "read", "body"]
        ]);
        512
    ]);
    let mut q = Agent::column_frame(&set).unwrap();
    let want = wire(&agent.request(&q).unwrap());
    assert_eq!(Agent::stream_columns(&wire(&q)), Some(want.clone()));
    let mut good = wire(&q);
    good.extend_from_slice(b" \r\n");
    assert_eq!(Agent::stream_columns(&good), Some(want.clone()));
    for i in [0, 7, 18, 42, good.len() - 5, good.len() - 8] {
        assert!(Agent::stream_columns(&good[..i]).is_none());
    }
    for tail in [b"[]".as_slice(), b",99]", b"true"] {
        let mut extra = good.clone();
        extra.extend_from_slice(tail);
        assert!(Agent::stream_columns(&extra).is_none());
    }
    q[6] = json!(want.len());
    assert_eq!(Agent::stream_columns(&wire(&q)), Some(want));
    let mut extra = q.clone();
    extra.as_array_mut().unwrap().push(q[6].clone());
    assert!(Agent::stream_columns(&wire(&extra)).is_none());
    q[5][511] = json!([true]);
    assert!(Agent::stream_columns(&wire(&q)).is_none());
    assert!(agent.request(&q).is_err());
}

#[test]
fn discovery_returns_a_bounded_non_executing_plan() {
    let mut a = fresh();
    let info = all(&mut a, json!(["show", "column_plan"]));
    let costs = all(&mut a, json!(["show", info[1]["costs"]]));
    assert_eq!(costs[1]["pairs"], 31);
    let q = &info[2]["example"];
    let p = a.request(q).unwrap();
    assert_eq!(p[3][1], 106);
    assert_eq!(p[4], false);
    assert_eq!(
        a.request(&p[3]).unwrap(),
        a.request(&json!([71, q[2]])).unwrap()
    );
    let example = json!([
        64,
        106,
        806,
        7,
        [
            ["a".repeat(64), "order", 100],
            4097,
            [[0, "ff".repeat(4096)]]
        ],
        [[]],
        262144
    ]);
    assert!(Agent::stream_columns(&wire(&example)).is_some());
    let mut overflow = example;
    overflow[5] = json!(vec![json!([]); 31]);
    assert!(Agent::stream_columns(&wire(&overflow)).is_some());
    overflow[5] = json!(vec![json!([]); 32]);
    assert!(Agent::stream_columns(&wire(&overflow)).is_none());
}

#[test]
fn every_declared_pure_step_preserves_the_canonical_stream() {
    let mut agent = fresh();
    let mut seen = std::collections::BTreeSet::new();
    for row in include_str!("../../ci/vectors.jsonl").lines().skip(10) {
        let v: Value = serde_json::from_str(row).unwrap();
        let input = json!(vec![json!([v[2], v[3]]); 3]);
        let packed = Agent::column_frame(&input).unwrap();
        assert!(seen.insert(packed[2].as_u64().unwrap()));
        let want = wire(&json!([71, 1, [v[4], v[4], v[4]]]));
        assert_eq!(
            Agent::stream_bundle(&wire(&json!([71, input]))).unwrap(),
            want
        );
        assert_eq!(
            Agent::stream_columns(&wire(&packed)).unwrap(),
            want,
            "{}",
            v[2]
        );
        assert_eq!(wire(&agent.request(&packed).unwrap()), want);
        let plan = agent.request(&json!([64, 107, input, 262149])).unwrap();
        assert_eq!(plan[3], packed);
        assert_eq!(plan[2][3], wire(&json!([71, input])).len());
        assert_eq!(plan[2][4], wire(&packed).len());
        assert_eq!(plan[4], false);
    }
    assert_eq!(seen.len(), 210);
}

#[test]
fn shared_and_changing_arguments_follow_masks_and_first_occurrence() {
    let mut a = fresh();
    let example = json!(["body_mode", [["2025-11-25", true], "read", "body"]]);
    for mask in 0..8 {
        let mut other = example.clone();
        if mask & 1 == 0 {
            other[1][0][1] = false.into();
        }
        if mask & 2 == 0 {
            other[1][1] = "claims".into();
        }
        if mask & 4 == 0 {
            other[1][2] = "claim_body".into();
        }
        let tasks = json!([example, other, example]);
        let mut c = Agent::column_frame(&tasks).unwrap();
        assert_eq!(c[3], mask);
        let answer = Agent::stream_bundle(&wire(&json!([71, tasks]))).unwrap();
        c[6] = answer.len().into();
        assert_eq!(Agent::stream_columns(&wire(&c)).unwrap(), answer);
        assert_eq!(wire(&a.request(&c).unwrap()), answer);
        c[6] = (answer.len() - 1).into();
        assert!(Agent::stream_columns(&wire(&c)).is_none());
        assert!(a.request(&c).is_err());
    }
}

#[test]
fn only_pure_rows_and_bounded_uncompressed_inputs_are_admitted() {
    let mut a = fresh();
    let host = json!([1, 2, 3, 4]);
    let wire_ok = json!([64, 106, 780, 1, [host], [[], []], 262144]);
    let mut malformed = Vec::new();
    for (i, value) in [
        (2, json!(71)),
        (2, json!(779)),
        (3, json!(2)),
        (3, json!(-1)),
        (4, json!([{"2":[1,0]}])),
        (4, json!([])),
        (5, json!([])),
        (5, json!([[], [1]])),
        (5, json!(vec![json!([]); 513])),
        (6, json!(262145)),
    ] {
        let mut q = wire_ok.clone();
        q[i] = value;
        malformed.push(q);
    }
    malformed.push(json!([64,106,780,0,[],[[host],[{"2":null}]],262144]));
    malformed.push(json!([
        64,
        106,
        803,
        7,
        [1, 2, "f".repeat(8000)],
        vec![json!([]); 512],
        262144
    ]));
    for q in malformed {
        assert!(Agent::stream_columns(&wire(&q)).is_none());
        assert!(a.request(&q).is_err());
    }
    let row = json!(["reader_scope", [host]]);
    for set in [
        json!([]),
        json!([["save_review", [null, 1]]]),
        json!([["reader_scope",[{"2":[0]}]]]),
        json!([row, ["reader_reset", [host, host]]]),
        json!([row, ["reader_scope", []]]),
    ] {
        assert!(Agent::pack_columns(&set, usize::MAX).is_err());
    }
    let input = json!([row]);
    let len = wire(&json!([71, input])).len();
    assert_eq!(
        Agent::pack_columns(&input, len).unwrap()[3],
        json!([71, input])
    );
    assert_eq!(
        Agent::pack_columns(&input, len - 1).unwrap()[3],
        Value::Null
    );
    let mut frame = wire(&wire_ok);
    assert!(Agent::stream_columns(&frame).is_some());
    frame.extend(b"[]");
    assert!(Agent::stream_columns(&frame).is_none());
}
