use super::*;
use crate::native::duel;

fn rows([t, m, u, n]: [u64; 4]) -> [[u64; 6]; plan::MIN_PAIRS] {
    std::array::from_fn(|i| [i as u64, (i % 2) as u64, t, m, u, n])
}

fn mismatch() -> Card {
    Card {
        arm: [true; 2],
        blocked: Some("host_mismatch".into()),
        ..Default::default()
    }
}

#[test]
fn an_incompatible_host_can_never_approve_or_hide_a_bad_arm() -> Result<()> {
    let a = rows([1000000, 1000000, 1000, 1000]);
    let mut b = rows([10000000, 10000000, 10000, 10000]);
    let mut c = mismatch();
    b[30][4] += 1;
    b[29][3] += 300001;
    c.observe("train", &[a, b], "0".into(), true)?;
    let x = c.local(0).unwrap();
    let y = c.local(1).unwrap();
    assert_eq!(x.flags(), [false; 3]);
    assert!(x.select(&c, 0)[5]);
    assert_eq!(y.flags(), [true, false, false]);
    assert_eq!(y.excluded, [true, false]);
    assert!(!y.select(&c, 1)[0]);
    let w = &c.strata[0].data[1];
    assert_eq!(w.positions, [[0, 0], [0, 29], [0, 30], [0, 0]]);
    assert_eq!(w.ends[2], [10000, 10001]);
    assert!(c.costs.is_empty());
    assert_eq!(c.thousand(), [false; 2]);
    assert_eq!(c.reason(), Some("host_mismatch"));
    c.observe("holdout", &[a, a], "1".into(), true)?;
    for i in 0..2 {
        let state = c.local(i).unwrap();
        assert!(state.copied);
        assert!(!state.select(&c, i)[0]);
    }
    Ok(())
}

#[test]
fn local_flags_match_the_existing_scorer_for_every_boundary_and_order() -> Result<()> {
    for x in [999, 1000, 1001, 969999, 970000, 970001, 1000000, 1000001] {
        for y in [999, 1000, 1001, 970000, 1000000, 1000001] {
            for col in 2..6 {
                for delta in [0, 30000, 30001] {
                    let mut a = rows([1000000, 1000000, x, y]);
                    a[30][col] += delta;
                    let report = duel::assess_single(&a).unwrap();
                    let mut c = mismatch();
                    c.observe("holdout", &[a, rows([1, 1, 1, 1])], "a".into(), true)?;
                    let state = c.local(0).unwrap();
                    assert_eq!(state.select(&c, 0)[0], report["eligible"]);
                    for (i, k) in ["speed_1000x", "memory_1000x"].into_iter().enumerate() {
                        assert_eq!(state.select(&c, 0)[5 + i], report[k]);
                    }
                }
            }
        }
    }
    Ok(())
}

#[test]
fn peer_baselines_are_veto_only_and_local_success_is_not_joint_success() -> Result<()> {
    let a = rows([100000, 100000, 100, 100]);
    let mut b = a;
    b[0][3] += 1;
    let mut c = mismatch();
    let same = rows([10000, 10000, 10000, 10000]);
    c.observe(
        "train_128",
        &[same, rows([20, 20, 21, 20])],
        "s".into(),
        false,
    )?;
    assert!(c.local(0).is_none());
    c.observe("train", &[a, b], "v".into(), true)?;
    assert!(!c.local(0).unwrap().missing);
    assert!(c.local(0).unwrap().select(&c, 0)[5]);
    assert!(c.local(1).unwrap().regression);
    assert!(!c.local(1).unwrap().select(&c, 1)[0]);
    let mut joint = Card {
        arm: [true; 2],
        ..Default::default()
    };
    joint.observe(
        "resident",
        &[a, rows([200000, 200000, 200, 200])],
        "f".into(),
        true,
    )?;
    for i in 0..2 {
        let x = joint.local(i).unwrap();
        assert_eq!(x.excluded, [false; 2]);
        assert!(!x.select(&joint, i)[0]);
    }
    assert_eq!(joint.reason(), Some("baseline_elapsed_ns_spread"));
    assert_eq!(joint.thousand(), [false; 2]);
    Ok(())
}

#[test]
fn no_malformed_or_overflowed_pair_and_no_cross_run_fabrication() {
    let a = rows([2000, 2000, 2, 2]);
    let mut c = mismatch();
    for (col, bad) in [(0, 0), (1, 1), (2, 0), (3, u64::MAX), (4, 0), (5, 0)] {
        let mut invalid = a;
        invalid[30][col] = bad;
        assert!(
            c.observe("trial", &[a, invalid], "s".into(), false)
                .is_err()
        );
        assert!(
            c.observe("trial", &[invalid, a], "s".into(), false)
                .is_err()
        );
    }
    assert!(
        c.observe("trial", &[a, rows([u64::MAX, 1, 1, 1])], "s".into(), false)
            .is_err()
    );
    assert!(c.strata.is_empty() && c.costs.is_empty());
}

#[test]
fn bounded_queries_keep_run_and_gate_and_refuse_ambiguity() -> Result<()> {
    let stamp = json!([u64::MAX, u64::MAX, "a".repeat(64)]);
    let other = json!([1, 1, "b".repeat(64)]);
    let mut index = Index {
        epoch: "d".repeat(64),
        proof: json!([null, null, null, stamp, other]),
        images: Default::default(),
        series: Default::default(),
    };
    let mut c = mismatch();
    let m = u64::MAX;
    c.observe(
        "train",
        &[rows([m, m, m / 1000 + 1, m / 1000 + 1]), rows([1, 1, 1, 1])],
        "s".into(),
        true,
    )?;
    index.series[2].insert("x".into(), c);
    index.series[2].insert("absent".into(), Card::default());
    let g = crate::Graph {
        replica: Some(Box::new(index)),
        ..Default::default()
    };
    let run = |key: Value| g.work_rows(&key);
    for key in [
        json!(["replicate", "strata"]),
        json!(["replicate", "strata", "ledger", 0]),
        json!(["replicate", "strata", "ledger", 0, "x"]),
        json!(["replicate", "strata", "filter", 0, "match"]),
        json!(["replicate", "strata", "ledger", 1, "absent"]),
    ] {
        let expected = run(key.clone()).unwrap();
        if key[2] == "filter" {
            assert_eq!(
                expected[2],
                json!(["work", ["replicate", "strata", "ledger", 0, "x"]])
            );
        }
        if key[4] == "absent" {
            assert!(expected[3][1].is_null());
            assert_eq!(expected[1][4], "gate");
            assert_eq!(expected[1][5], other[2]);
        }
        let mut got = vec![];
        let mut q = json!(["work", key, 256]);
        loop {
            let page = g.ask(&q).unwrap();
            assert!(page.to_string().len() < 256);
            got.extend(page[3].as_array().unwrap().iter().cloned());
            if page[2].is_null() {
                break;
            }
            assert!(got.len() < expected.len());
            q = json!(["work", key, 256, page[2]]);
        }
        assert_eq!(got, expected);
    }
    for v in [
        json!(["ledger", 2]),
        json!(["ledger", "0"]),
        json!(["ledger", 0.0]),
        json!(["ledger", 0, "absent", null]),
        json!(["ledger", 0, "missing"]),
        json!(["filter", 0, "speed"]),
        json!(["filter", 0]),
        json!(["x", 0]),
    ] {
        let mut q = json!(["replicate", "strata"]);
        q.as_array_mut()
            .unwrap()
            .extend(v.as_array().unwrap().iter().cloned());
        assert!(run(q).is_none());
    }
    Ok(())
}
