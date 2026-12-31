#[path = "../original/discovery.rs"]
pub(super) mod original;
use original::Original;
use wtn_zyme::Discovery;

const INPUT: [u64; 12] = [1, 2, 3, 4, 7, 7, 31, 5, 106, 106, 1, 106];
const MAX: u64 = u64::MAX;

#[test]
fn all_flags_role_changes_and_cost_edges_match_each_wtn_decision() {
    assert!(original::pinned());
    let mut bins = [0; 4];
    for n in [0, 1, 32, 63, 64] {
        let history: Vec<_> = (0..n).map(|i| [10 + i, 110 + i, 3 + i, 100]).collect();
        let wtn = Original::prepare(&history).unwrap();
        let z = Discovery::prepare(&history).unwrap();
        let mut interpreted = Discovery::interpreted(&history).unwrap();
        let mut check = |x| {
            let expected = wtn.check(x);
            let y = z.check(x).unwrap();
            assert_eq!(interpreted(x).unwrap(), expected, "{n} {x:?}");
            assert_eq!(y, expected, "{n} {x:?}");
            bins[y[0] as usize] += 1;
        };
        for flags in 0..128 {
            let mut x = INPUT;
            x[6] = flags;
            x[9] = MAX;
            x[10] = 2;
            x[11] = MAX;
            check(x);
            for i in 0..12 {
                for v in [
                    0,
                    1,
                    2,
                    3,
                    4,
                    5,
                    7,
                    10,
                    19,
                    20,
                    21,
                    63,
                    64,
                    100,
                    105,
                    106,
                    110,
                    127,
                    1_000_000_000,
                    1_000_000_001,
                    MAX,
                ] {
                    if i == 6 && v > 127 {
                        continue;
                    }
                    let mut y = x;
                    y[i] = v;
                    check(y);
                }
            }
        }
    }
    assert!(bins.into_iter().all(|n| n > 0));
}

#[test]
fn retention_ambiguity_and_overflow_never_become_new_credits() {
    for rows in [
        vec![[0, 2, 3, 1]],
        vec![[1, 0, 3, 1]],
        vec![[1, 2, 0, 1]],
        vec![[1, 2, 3, 1], [1, 4, 5, 1]],
        vec![[1, 2, 3, 1], [4, 2, 5, 1]],
        vec![[1, 2, 3, MAX], [4, 5, 6, 1]],
        (1..=65).map(|i| [i, i, 3, 0]).collect(),
    ] {
        assert!(Original::prepare(&rows).is_none());
        assert!(Discovery::prepare(&rows).is_err());
    }
    for spent in [0, MAX - 106, MAX - 105, MAX] {
        let history = [[7, 8, 9, spent]];
        let wtn = Original::prepare(&history).unwrap();
        let z = Discovery::prepare(&history).unwrap();
        for cap in [105, 106, MAX] {
            for reserve in [105, 106, MAX] {
                let mut x = INPUT;
                x[9] = cap;
                x[11] = reserve;
                for (idx, v) in [(0, 1), (0, 7), (1, 8), (2, 9), (6, 95)] {
                    let mut y = x;
                    y[idx] = v;
                    assert_eq!(z.check(y).unwrap(), wtn.check(y));
                }
            }
        }
    }
}

#[test]
fn no_inventory_required_and_equal_aggregate_never_merges_distinct_outcomes() {
    let empty = Discovery::prepare(&[]).unwrap();
    let mut x = INPUT;
    assert_eq!(empty.check(x).unwrap(), [3, 106, 6, 100]);
    x[8] = 100;
    assert_eq!(empty.check(x).unwrap(), [3, 100, 5, 95]);
    x[6] = 128;
    assert!(empty.check(x).is_err());
    let prior = Discovery::prepare(&[[1, 9, 10, 0], [8, 2, 7, 0]]).unwrap();
    let mut fresh = INPUT;
    fresh[0] = 4;
    fresh[1] = 5;
    let mut contested = fresh;
    contested[6] |= 64;
    let mut capped = fresh;
    capped[11] -= 1;
    let rows = [INPUT, fresh, contested, capped, INPUT];
    let outputs = rows.map(|v| prior.check(v).unwrap());
    assert_eq!(
        outputs,
        [
            [1, 0, 0, 0],
            [3, 106, 6, 100],
            [0, 0, 0, 0],
            [2, 0, 0, 0],
            [1, 0, 0, 0]
        ]
    );
    let other = Discovery::prepare(&[[4, 5, 9, 0]]).unwrap();
    let corrected = [INPUT, fresh].map(|v| other.check(v).unwrap());
    assert_eq!(corrected, [outputs[1], outputs[0]]);
    assert_eq!(
        outputs[0][3] + outputs[1][3],
        corrected[0][3] + corrected[1][3]
    );
}
