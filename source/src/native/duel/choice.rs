use serde_json::{Value, json};

use crate::plan::MIN_PAIRS;
pub(super) const LIMIT_BP: u64 = crate::plan::MAX_SPREAD_BP;

pub(crate) fn spread(min: u64, max: u64) -> Option<u64> {
    ((u128::from(max) - u128::from(min)) * 10_000)
        .div_ceil(u128::from(min))
        .try_into()
        .ok()
}

pub(crate) fn gain(low: u64, high: u64) -> bool {
    u128::from(high) * 100 < u128::from(low) * 97
}

pub(crate) fn floor_milli(low: u64, high: u64) -> Option<u64> {
    (u128::from(low) * 1000 / u128::from(high)).try_into().ok()
}

fn summary(rows: &[[u64; 6]], column: usize) -> Option<[u64; 6]> {
    let mut values: Vec<_> = rows.iter().map(|row| row[column]).collect();
    values.sort_unstable();
    let min = *values.first()?;
    let max = *values.last()?;
    let rank = |percent: u128| {
        let position = (percent * values.len() as u128).div_ceil(100);
        values[position as usize - 1]
    };
    Some([min, rank(50), rank(95), rank(99), max, spread(min, max)?])
}

pub(crate) fn assess(rows: &[[u64; 6]]) -> Option<Value> {
    if !(1..=4096).contains(&rows.len()) {
        return None;
    }
    valid(rows).then_some(())?;
    score(rows)
}

pub(crate) fn valid(rows: &[[u64; 6]]) -> bool {
    rows.iter()
        .enumerate()
        .all(|(i, r)| r[..2] == [i as u64, (i % 2) as u64] && !r[2..].contains(&0))
}

pub(crate) fn repeated(a: &[[u64; 6]], b: &[[u64; 6]]) -> Option<Value> {
    if a.len() != MIN_PAIRS || b.len() != MIN_PAIRS || a == b || !valid(a) || !valid(b) {
        return None;
    }
    score(&[a, b].concat())
}

fn score(rows: &[[u64; 6]]) -> Option<Value> {
    let metrics = ["elapsed_ns", "peak_bytes"];
    let baseline = [summary(rows, 2)?, summary(rows, 3)?];
    let candidate = [summary(rows, 4)?, summary(rows, 5)?];
    let mut reasons = Vec::new();
    if rows.len() < MIN_PAIRS {
        reasons.push("pairs_lt_31".to_owned());
    }
    let mut improved = false;
    let mut ratio_milli = [0u64; 2];
    let mut thousandfold = [false; 2];
    for (i, metric) in metrics.iter().enumerate() {
        let [low, _, _, _, _, before_spread] = baseline[i];
        let [_, _, _, _, high, after_spread] = candidate[i];
        if before_spread > LIMIT_BP {
            reasons.push(format!("baseline_{metric}_spread"));
        }
        if after_spread > LIMIT_BP {
            reasons.push(format!("candidate_{metric}_spread"));
        }
        let lower = u128::from(low);
        let upper = u128::from(high);
        if upper > lower {
            reasons.push(format!("{metric}_regression"));
        }
        improved |= gain(low, high);
        ratio_milli[i] = floor_milli(low, high)?;
        thousandfold[i] = upper * 1000 <= lower;
    }
    if !improved {
        reasons.push("no_drop_gt_3pct".to_owned());
    }
    let eligible = reasons.is_empty();
    Some(json!({
        "pairs":rows.len(),"min_pairs":MIN_PAIRS,"limit_bp":LIMIT_BP,
        "metrics":metrics,"fields":["min","p50","p95","p99","max","spread_bp"],
        "baseline":baseline,"candidate":candidate,"ratio_milli":ratio_milli,
        "eligible":eligible,"speed_1000x":eligible && thousandfold[0],
        "memory_1000x":eligible && thousandfold[1],"reasons":reasons
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(n: usize, [t, p, u, q]: [u64; 4]) -> Vec<[u64; 6]> {
        (0..n as u64).map(|i| [i, i % 2, t, p, u, q]).collect()
    }

    fn hold(rows: &[[u64; 6]], reason: &str) {
        let v = assess(rows).unwrap();
        assert_eq!(v["reasons"], json!([reason]));
        for key in ["eligible", "speed_1000x", "memory_1000x"] {
            assert_eq!(v[key], false);
        }
    }

    #[test]
    fn nearest_rank_keeps_both_arms_and_resources_separate() {
        let mut rows = pairs(31, [0; 4]);
        for [i, _, t, p, u, q] in &mut rows {
            *t = 2030 - *i;
            *p = 4000 + *i;
            *u = 1000 + *i;
            *q = 3030 - *i;
        }
        let v = assess(&rows).unwrap();
        assert_eq!(
            v["baseline"],
            json!([
                [2000, 2015, 2029, 2030, 2030, 150],
                [4000, 4015, 4029, 4030, 4030, 75]
            ])
        );
        assert_eq!(
            v["candidate"],
            json!([
                [1000, 1015, 1029, 1030, 1030, 300],
                [3000, 3015, 3029, 3030, 3030, 100]
            ])
        );
        assert_eq!(v["ratio_milli"], json!([1941, 1320]));
        assert_eq!(v["eligible"], true);
    }

    #[test]
    fn strict_drop_and_no_tradeoffs() {
        hold(&pairs(31, [10000, 10000, 9700, 9700]), "no_drop_gt_3pct");
        for costs in [[10000, 10000, 9699, 10000], [10000, 10000, 10000, 9699]] {
            assert_eq!(assess(&pairs(31, costs)).unwrap()["eligible"], true);
        }
        hold(
            &pairs(31, [10000, 10000, 10001, 10]),
            "elapsed_ns_regression",
        );
        hold(
            &pairs(31, [10000, 10000, 10, 10001]),
            "peak_bytes_regression",
        );
    }

    #[test]
    fn a_single_maximum_can_block_a_drop_even_beyond_p99() {
        let mut rows = pairs(100, [10000, 10000, 9601, 10000]);
        for row in &mut rows {
            row[4] += row[0];
        }
        let v = assess(&rows).unwrap();
        assert_eq!(
            v["candidate"][0],
            json!([9601, 9650, 9695, 9699, 9700, 104])
        );
        hold(&rows, "no_drop_gt_3pct");
        rows[99][4] -= 1;
        assert_eq!(assess(&rows).unwrap()["eligible"], true);
    }

    #[test]
    fn every_spread_is_rounded_up_and_gates_both_claims() {
        for (column, reason) in [
            (2, "baseline_elapsed_ns_spread"),
            (3, "baseline_peak_bytes_spread"),
            (4, "candidate_elapsed_ns_spread"),
            (5, "candidate_peak_bytes_spread"),
        ] {
            let mut rows = pairs(31, [40_000_000, 40_000_000, 20_000, 20_000]);
            rows[30][column] = rows[0][column] / 100 * 103;
            assert_eq!(assess(&rows).unwrap()["eligible"], true);
            rows[30][column] += 1;
            hold(&rows, reason);
        }
    }

    #[test]
    fn only_the_worst_case_can_meet_each_thousandfold_threshold() {
        let mut rows = pairs(31, [100000, 100000, 100, 100]);
        let exact = assess(&rows).unwrap();
        assert_eq!(exact["ratio_milli"], json!([1000000, 1000000]));
        assert_eq!(exact["speed_1000x"], true);
        assert_eq!(exact["memory_1000x"], true);
        rows[30][4] = 101;
        let slow = assess(&rows).unwrap();
        assert_eq!(slow["ratio_milli"], json!([990099, 1000000]));
        assert_eq!(slow["speed_1000x"], false);
        assert_eq!(slow["memory_1000x"], true);
        rows[30][4] = 100;
        rows[0][3] -= 1;
        let peak = assess(&rows).unwrap();
        assert_eq!(peak["speed_1000x"], true);
        assert_eq!(peak["memory_1000x"], false);
    }

    #[test]
    fn wide_products_and_unrepresentable_evidence() {
        let m = u64::MAX;
        let v = assess(&pairs(31, [m, m, 1000, m / 1000 + 1])).unwrap();
        assert_eq!(v["ratio_milli"], json!([m, 999999]));
        assert_eq!(v["speed_1000x"], true);
        assert_eq!(v["memory_1000x"], false);
        assert!(assess(&pairs(31, [m, m, 999, 1000])).is_none());
        let mut rows = pairs(31, [m, m, 1, 1000]);
        rows[0][4] = m;
        assert!(assess(&rows).is_none());
    }

    #[test]
    fn short_or_invalid_pairs_never_claim() {
        let costs = [1000, 1000, 1, 1];
        assert!(assess(&[]).is_none());
        for n in [1, 30] {
            hold(&pairs(n, costs), "pairs_lt_31");
        }
        assert_eq!(assess(&pairs(4096, costs)).unwrap()["eligible"], true);
        assert!(assess(&pairs(4097, costs)).is_none());
        let valid = pairs(31, costs);
        for column in 2..6 {
            let mut rows = valid.clone();
            rows[30][column] = 0;
            assert!(assess(&rows).is_none());
        }
        let mut duplicate = valid.clone();
        duplicate[30] = duplicate[28];
        assert!(assess(&duplicate).is_none());
        let mut wrong_first = valid;
        wrong_first[29][1] = 0;
        assert!(assess(&wrong_first).is_none());
    }
}
