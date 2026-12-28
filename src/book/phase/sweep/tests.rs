use super::*;
use crate::book::phase::{Plan, encode};
use serde_json::json;

fn program(spec: [i32; 4], limit: usize) -> R<Sweep> {
    let out = compile(&"ab".repeat(32).into(), &json!(spec), &json!(limit))?;
    let bytes = hex::decode(out[5].as_str().unwrap()).unwrap();
    let plan = Sweep::open(&bytes, &post::revision(&out[4])?)?;
    assert_eq!(out[2], json!([spec, plan.bounds(), plan.cost(), limit]));
    assert_eq!(plan.revision(), [0xab; 32]);
    assert_eq!(out[3], 48);
    assert_eq!(out[6], false);
    Ok(plan)
}

#[test]
fn canonical_interval_arithmetic_has_no_truncation() {
    for spec in [
        [-1, 1, 0, 1],
        [0, 0, 0, 1],
        [1, 32769, 0, 1],
        [0, 1, 1, 0],
        [0, 1, 0, 2],
        [0, 1, -1, 1],
        [0, 1, -1, 2],
        [65535, 2, 0, 1],
        [65535, 1, 1, 2],
        [1, 32768, 32768, 2],
        [0, 1, 1, 1025],
        [0, 1, i32::MAX, 1024],
        [65535, 1, i32::MIN, 1024],
    ] {
        assert!(program(spec, MAX_REPLY).is_err(), "{spec:?}")
    }
    for limit in [0, MAX_REPLY + 1, usize::MAX] {
        assert!(program([0, 1, 0, 1], limit).is_err())
    }
    for spec in [
        json!([]),
        json!([0, 1, 0, 1, 0]),
        json!([0, 1, 0.0, 1]),
        json!([1, "2", 0, 1]),
    ] {
        assert!(compile(&"ab".repeat(32).into(), &spec, &json!(512)).is_err())
    }
    for spec in [
        [65535, 1, -65535, 2],
        [0, 32768, 32768, 2],
        [0, 1, 65535, 2],
    ] {
        assert_eq!(program(spec, MAX_REPLY).unwrap().bounds(), [0, 65535]);
    }
    assert_eq!(
        program([0, 32768, 1, 1024], MAX_REPLY).unwrap().positions(),
        MAX_READS
    );
}

#[test]
fn one_step_matches_direct_counts_for_every_alignment_and_direction() {
    let mut book = PhaseBook::default();
    book.apply([2, 0, 0, 1_000_000]).unwrap();
    for id in (0..2000).chain(64512..=65535) {
        if id % 5 != 3 {
            assert_eq!(book.apply([5, 0, id, 8]).unwrap()[0], 1);
            if id % 4 == 0 {
                assert_eq!(book.apply([6, 0, id, 0]).unwrap()[0], 1);
            }
        }
    }
    let mut saw = [false; 2];
    for offset in 0..64 {
        for width in [1, 63, 64, 65, 127, 191, 192, 255, 256, 385] {
            for step in [-67, -1, 1, 63, 64] {
                let first = if step < 0 {
                    65024 + offset
                } else {
                    800 + offset
                };
                let plan = program([first, width, step, 3], MAX_REPLY).unwrap();
                let cost = plan.cost();
                assert!(cost[1] <= cost[0] && cost[3] <= cost[2]);
                assert_eq!(cost[0] > cost[1], cost[4] > 0);
                saw[usize::from(cost[4] > 0)] = true;
                let mut want = Vec::new();
                for i in 0..3 {
                    let frame = encode(
                        &[0xab; 32],
                        &json!(1),
                        &json!([[first + i * step, i32::from(width > 1), width, 1]]),
                    )
                    .unwrap();
                    let p = Plan::embedded(&frame, &[0xab; 32]).unwrap();
                    want.extend(
                        p.render(0, |id| {
                            if id % 5 == 3 {
                                None
                            } else if id % 4 == 0 {
                                Some("cancelled")
                            } else {
                                Some("offered")
                            }
                        })
                        .unwrap(),
                    );
                }
                assert_eq!(plan.indexed(&book).unwrap(), want);
                let mut n = 0;
                let generic = plan
                    .render(0, |id| {
                        n += 1;
                        if id % 5 == 3 {
                            None
                        } else if id % 4 == 0 {
                            Some("cancelled")
                        } else {
                            Some("offered")
                        }
                    })
                    .unwrap();
                assert_eq!(n, cost[3]);
                assert_eq!(generic, want);
            }
        }
    }
    assert_eq!(saw, [true, true]);
}

#[test]
fn full_sweep_limits_and_minimal_reads_are_exact() {
    let sweep = program([0, 32768, 64, 513], MAX_REPLY).unwrap();
    assert_eq!(sweep.cost(), [262656, 1536, 16809984, 98304, 512]);
    let book = PhaseBook::default();
    let out = sweep.indexed(&book).unwrap();
    assert_eq!(
        out,
        b"{\"counts\":{\"missing\":32768},\"day\":0}\n".repeat(513)
    );
    let exact = program([32768, 32768, -64, 513], out.len()).unwrap();
    assert_eq!(exact.indexed(&book).unwrap(), out);
    let short = program([32768, 32768, -64, 513], out.len() - 1).unwrap();
    assert_eq!(short.indexed(&book), Err((4, 512)));
    assert_eq!(short.render(0, |_| None), Err((4, 512)));
}

#[test]
fn shifted_phase_disappears_and_returns_without_a_zero_bucket() {
    let sweep = program([0, 512, 64, 7], MAX_REPLY).unwrap();
    let mut n = 0;
    let out = sweep
        .render(19, |id| {
            n += 1;
            match id {
                0..=63 | 831..=842 => Some("paid"),
                210..=223 => Some("offered"),
                284..=289 => Some("review"),
                _ => None,
            }
        })
        .unwrap();
    let rows: Vec<_> = std::str::from_utf8(&out)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str::<Value>(s).unwrap())
        .collect();
    assert_eq!(rows.len(), 7);
    assert_eq!(n, sweep.cost()[3]);
    assert_eq!(rows[0]["counts"]["paid"], 64);
    assert!(rows[1]["counts"].get("paid").is_none());
    assert_eq!(rows[6]["counts"]["paid"], 12);
    assert!(rows.iter().all(|v| {
        v["day"] == 19
            && v["counts"]
                .as_object()
                .unwrap()
                .values()
                .map(|x| x.as_u64().unwrap())
                .sum::<u64>()
                == 512
    }));
}
