use super::{all, floor_trace::independent, fresh};
use serde_json::{Value, json};
use wtn_zyme::{Agent, floor::Trace, origins::Matches};

#[path = "../original/origins.rs"]
mod oracle;

const TABLE: [[u64; 7]; 4] = [
    [2, 1, 101, 201, 0, 100, 200],
    [3, 2, 102, 202, 1, 101, 201],
    [3, 2, 103, 203, 1, 101, 201],
    [4, 3, 104, 204, 2, 102, 202],
];

fn compare(trace: &Trace, patterns: impl Iterator<Item = Vec<u8>>) {
    let index = trace.origin_index();
    let rows = trace.origin_rows();
    let histories: Vec<_> = (0..trace.points().len())
        .map(|id| oracle::History::new(trace, id))
        .collect();
    for pattern in patterns {
        let expected = oracle::enumerate(histories.iter().copied(), &pattern);
        assert_eq!(trace.origins(&pattern), Ok(expected), "{pattern:?}");
        assert_eq!(index.query(&pattern), Ok(expected), "{pattern:?}");
        assert_eq!(rows.query(&pattern), Ok(expected), "{pattern:?}");
    }
}

#[test]
fn every_observation_of_a_three_step_word_matches_all_wtn_starts() {
    let table = json!(TABLE);
    let alphabet = b".1234567";
    for mut k in 0..12usize.pow(3) {
        let mut steps = [[0; 3]; 3];
        for r in &mut steps {
            *r = [k % 3, 1 + k / 3 % 4, 0];
            k /= 12;
        }
        let t = Trace::parse(&json!(0), &table, &json!(steps)).unwrap();
        compare(
            &t,
            (0..512).map(|j| vec![alphabet[j % 8], alphabet[j / 8 % 8], alphabet[j / 64]]),
        );
        if steps[2][0] != 1 {
            steps[2][2] = 1;
            let t = Trace::parse(&json!(4), &table, &json!(steps)).unwrap();
            compare(
                &t,
                (0..64).map(|j| vec![alphabet[j % 8], alphabet[j / 8], b'?']),
            );
        }
    }
}

#[test]
fn sixty_five_origins_coalesce_and_a_missing_ack_keeps_both_sides() {
    let table = json!(
        (1u64..=64)
            .map(|i| [i + 1, i, i + 100, i + 200, i - 1, i + 99, i + 199])
            .collect::<Vec<_>>()
    );
    let mut steps: Vec<_> = (1..=64)
        .map(|id| [if id == 1 { 0 } else { 2 }, id, 0])
        .collect();
    let t = Trace::parse(&json!(0), &table, &json!(steps)).unwrap();
    let x = t.origins(&[b'.'; 64]).unwrap();
    assert_eq!((x.starts, x.ends), ((1u128 << 65) - 1, 1u128 << 64));
    let mut word = [b'.'; 64];
    word[0] = b'5';
    word[63] = b'7';
    assert_eq!(t.origins(&word).unwrap().starts, 1);
    for i in 0..64 {
        steps[i][2] = 1;
        let t = Trace::parse(&json!(0), &table, &json!(steps)).unwrap();
        let mut pattern = vec![b'.'; i + 1];
        pattern[i] = b'?';
        assert_eq!(
            t.origin_index().query(&pattern),
            Ok(Matches {
                starts: (1u128 << (i + 1)) - 1,
                ends: 0,
                unknown: Some([i as u8, i as u8, i as u8 + 1]),
                first_empty: None
            })
        );
        compare(&t, std::iter::once(pattern));
        steps[i][2] = 0;
    }
}

#[test]
fn partial_evidence_cannot_skip_input_or_cross_a_lost_write() {
    let steps = json!([[1, 1, 0], [2, 2, 1], [1, 4, 0]]);
    let t = Trace::parse(&json!(0), &json!(TABLE), &steps).unwrap();
    let index = t.origin_index();
    for p in ["", "1", "1.", "1?6", "1x", "7!", "??", "1\u{ff1f}"] {
        let a = t.origins(p.as_bytes());
        assert!(a.is_err(), "{p}");
        assert_eq!(index.query(p.as_bytes()), a);
        assert_eq!(t.origin_rows().query(p.as_bytes()), a);
    }
    assert_eq!(index.query(b"1?").unwrap().first_empty, Some(1));
    assert_eq!(index.query(b"7?").unwrap().first_empty, Some(0));
    assert_eq!(index.query(b"6?").unwrap().unknown, Some([1, 1, 2]));
    let mut bad = steps.clone();
    bad[2][2] = json!(1);
    for args in [
        json!([TABLE, bad, "6?"]),
        json!([TABLE, steps, null]),
        json!([TABLE, steps, ".?6"]),
    ] {
        assert!(Agent::preview_task(&json!("pq_floor_match"), &args).is_err());
    }
    let mut broken = TABLE;
    broken[1][4] = 0;
    let b = Trace::parse(&json!(0), &json!(broken), &steps).unwrap();
    assert_eq!(b.origins(b".?").unwrap().first_empty, Some(1));
}

#[test]
fn match_is_discoverable_bounded_and_read_only() {
    let mut a = fresh();
    let plan = a.tool(
        &json!({"call":"task","args":["run","pq_floor_ir",[5]],"tokens":512,"remaining":2048}),
    );
    assert_eq!(
        plan["data"][0]["preview"]["stdin"][0], "pq_floor_match",
        "{plan}"
    );
    assert!(plan.to_string().len() <= 512 && plan.get("next").is_none());
    let key = "checkpoint.origins";
    let hit = all(&mut a, json!(["show", format!("wtn-zyme#{key}")]));
    assert_eq!(hit[1]["args"][1], "pq_floor_match");
    assert_eq!(
        all(
            &mut a,
            json!([
                "guard",
                key,
                "uses",
                "checkpoint.floor_trace",
                key,
                "checked_by",
                "proof/floortrace/Origins.lean",
                key,
                "measured_by",
                "checkpoint.trace_cost",
                key,
                "excludes",
                "retry_uncertain_write"
            ])
        ),
        [json!([1, 4])]
    );
    let args = json!([TABLE, [[0, 1, 0], [2, 2, 0], [2, 4, 1], [1, 3, 0]], ".7?"]);
    let page = a.tool(
        &json!({"call":"task","args":["run","pq_floor_match",args],"tokens":384,"remaining":2048}),
    );
    assert!(
        page.to_string().len() <= 384 && page.get("next").is_none(),
        "{page}"
    );
    let r = &page["data"][0];
    assert_eq!(r["authority"], "none");
    assert_eq!(r["dispatch"], false);
    let p = &r["preview"];
    assert_eq!(p["starts"], "00000000000000003");
    assert_eq!(p["ends"], Value::Null);
    assert_eq!(p["unknown"], json!([2, 2, 4]));
    assert_eq!(p["retry"], false);
    assert_eq!(p["verified"], false);
    assert!(p["current"].is_null());
}
