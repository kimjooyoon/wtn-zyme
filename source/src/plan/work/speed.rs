use crate::{Value, json};
use std::collections::BTreeSet;

const MAX_PAIRS: usize = 256;
const MAX_INPUT: u64 = (1 << 53) - 1;

fn digest(value: &Value) -> Option<&str> {
    let s = value.as_str()?;
    (s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))).then_some(s)
}

fn positive(value: &Value) -> Option<u64> {
    value.as_u64().filter(|n| (1..=MAX_INPUT).contains(n))
}

struct Sample<'a> {
    work: &'a str,
    output: &'a str,
    elapsed: u64,
    checks: u64,
}

fn sample(value: &Value) -> Option<Sample<'_>> {
    let [work, output, elapsed, checks] = value.as_array()?.as_slice() else {
        return None;
    };
    Some(Sample {
        work: digest(work)?,
        output: digest(output)?,
        elapsed: positive(elapsed)?,
        checks: positive(checks)?,
    })
}

fn ratio(before: u64, after: u64) -> [u64; 2] {
    let (mut a, mut b) = (before, after);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    [before / a, after / a]
}

pub(super) fn compare(graph_epoch: &str, rows: &[Value]) -> Option<Vec<Value>> {
    if graph_epoch.is_empty() || !(1..=MAX_PAIRS).contains(&rows.len()) {
        return None;
    }
    let mut seen = BTreeSet::new();
    let mut elapsed = [0u64; 2];
    let mut checks = [0u64; 2];
    let mut regressions = 0usize;
    for row in rows {
        let [epoch, before, after] = row.as_array()?.as_slice() else {
            return None;
        };
        if epoch.as_str()? != graph_epoch {
            return None;
        }
        let before = sample(before)?;
        let after = sample(after)?;
        if before.work != after.work || before.output != after.output || !seen.insert(before.work) {
            return None;
        }
        elapsed[0] = elapsed[0].checked_add(before.elapsed)?;
        elapsed[1] = elapsed[1].checked_add(after.elapsed)?;
        checks[0] = checks[0].checked_add(before.checks)?;
        checks[1] = checks[1].checked_add(after.checks)?;
        regressions += usize::from(after.checks > before.checks);
    }
    let delta = i64::try_from(checks[1])
        .ok()?
        .checked_sub(i64::try_from(checks[0]).ok()?)?;
    let mut hold = Vec::new();
    if rows.len() < 3 {
        hold.push("insufficient_pairs");
    }
    if regressions > 0 {
        hold.push("checks_increased");
    }
    let met = hold
        .is_empty()
        .then_some(u128::from(elapsed[0]) >= 3 * u128::from(elapsed[1]));
    Some(vec![json!({
        "epoch":graph_epoch,"pairs":rows.len(),"evidence":"unverified",
        "scope":"wall_including_queue","elapsed_ns":elapsed,"ratio":ratio(elapsed[0],elapsed[1]),
        "checks":checks,"checks_delta":delta,"check_regressions":regressions,
        "at_least_3x":met,"hold":hold,"activate":false,"promote":false,"dispatch":false,"authority":[]
    })])
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPOCH: &str = "53123456789abcdef0123456789abcdef0123456789abcdef0123456789abcde";

    fn pair(work: usize, before: u64, after: u64, old: u64, new: u64) -> Value {
        let work = format!("{work:064x}");
        let output = "e".repeat(64);
        json!([
            EPOCH,
            [work, output, before, old],
            [work, output, after, new]
        ])
    }

    fn report(rows: &[Value]) -> Value {
        let [row]: [Value; 1] = compare(EPOCH, rows).unwrap().try_into().unwrap();
        row
    }

    #[test]
    fn threshold_and_anomalous_work_use_total_wall_time() {
        let mut rows = [
            pair(1, 8, 1, 5, 2),
            pair(2, 8, 1, 4, 4),
            pair(3, 14, 8, 2, 1),
        ];
        assert_eq!(
            report(&rows),
            json!({
                "epoch":EPOCH,"pairs":3,"evidence":"unverified",
                "scope":"wall_including_queue","elapsed_ns":[30,10],"ratio":[3,1],
                "checks":[11,7],"checks_delta":-4,"check_regressions":0,
                "at_least_3x":true,"hold":[],"activate":false,"promote":false,"dispatch":false,"authority":[]
            })
        );
        rows[2][1][2] = json!(15);
        assert_eq!(report(&rows)["at_least_3x"], true);
        rows[2][1][2] = json!(13);
        let under = report(&rows);
        assert_eq!(under["ratio"], json!([29, 10]));
        assert_eq!(under["at_least_3x"], false);
        rows[2][2][2] = json!(1000);
        let slow = report(&rows);
        assert_eq!(slow["ratio"], json!([29, 1002]));
        assert_eq!(slow["at_least_3x"], false);
        rows.reverse();
        assert_eq!(report(&rows), slow);
    }

    #[test]
    fn no_claim_for_short_series_or_a_hidden_increase() {
        let rows = [
            pair(1, 4, 1, 9, 1),
            pair(2, 4, 1, 4, 4),
            pair(3, 4, 1, 1, 2),
        ];
        for n in [1, 2] {
            let short = report(&rows[..n]);
            assert_eq!(short["hold"], json!(["insufficient_pairs"]));
            assert_eq!(short["at_least_3x"], Value::Null);
        }
        let held = report(&rows);
        assert_eq!(held["checks_delta"], -7);
        assert_eq!(held["check_regressions"], 1);
        assert_eq!(held["hold"], json!(["checks_increased"]));
        assert_eq!(held["at_least_3x"], Value::Null);
        let both = report(&rows[2..]);
        assert_eq!(both["checks_delta"], 1);
        assert_eq!(
            both["hold"],
            json!(["insufficient_pairs", "checks_increased"])
        );
    }

    #[test]
    fn bounded_totals_and_exact_large_products() {
        assert!(compare(EPOCH, &[]).is_none());
        let mut rows: Vec<_> = (0..256)
            .map(|i| pair(i, MAX_INPUT, MAX_INPUT, MAX_INPUT, 1))
            .collect();
        let full = report(&rows);
        assert_eq!(
            full["elapsed_ns"],
            json!([256 * MAX_INPUT, 256 * MAX_INPUT])
        );
        assert_eq!(full["ratio"], json!([1, 1]));
        assert_eq!(full["checks_delta"], 256 - 256 * MAX_INPUT as i64);
        assert_eq!(full["at_least_3x"], false);
        rows.push(pair(256, 1, 1, 1, 1));
        assert!(compare(EPOCH, &rows).is_none());
        let third = MAX_INPUT / 3;
        let mut big = [
            pair(0, 3 * third, third, 1, 1),
            pair(1, 3 * third, third, 1, 1),
            pair(2, 3 * third, third, 1, 1),
        ];
        assert_eq!(report(&big)["at_least_3x"], true);
        big[2][1][2] = json!(3 * third - 1);
        assert_eq!(report(&big)["at_least_3x"], false);
    }

    #[test]
    fn mismatched_work_or_output_invalidates_the_entire_series() {
        let rows = [1, 2, 3, 4].map(|i| pair(i, 9, 1, 2, 1));
        assert_eq!(report(&rows)["at_least_3x"], true);
        for side in [1, 2] {
            for field in [0, 1] {
                let mut changed = rows.clone();
                changed[3][side][field] = json!("f".repeat(64));
                assert!(compare(EPOCH, &changed).is_none());
            }
        }
    }

    #[test]
    fn reject_repeated_work_and_mixed_epochs() {
        let good = pair(1, 3, 1, 1, 1);
        let mut conflict = good.clone();
        conflict[1][1] = json!("f".repeat(64));
        conflict[2][1] = json!("f".repeat(64));
        assert!(compare(EPOCH, &[good.clone(), pair(2, 1, 1, 1, 1), conflict]).is_none());
        assert!(compare(EPOCH, &[good.clone(), good.clone()]).is_none());
        assert!(compare("other", std::slice::from_ref(&good)).is_none());
        let mut stale = pair(3, 3, 1, 1, 1);
        stale[0] = json!("f".repeat(64));
        assert!(compare(EPOCH, &[good.clone(), pair(2, 3, 1, 1, 1), stale]).is_none());
    }

    #[test]
    fn reject_flat_rows_and_wrong_tuple_lengths() {
        let good = pair(1, 3, 1, 1, 1);
        let legacy = json!([EPOCH, good[1][0], good[1][1], 3, 1, 1, 1]);
        let short = json!([EPOCH, good[1]]);
        let long = json!([EPOCH, good[1], good[2], null]);
        for malformed in [Value::Null, legacy, short, long] {
            assert!(compare(EPOCH, &[malformed]).is_none());
        }
        for side in [1, 2] {
            for len in [0, 1, 2, 3, 5] {
                let mut row = good.clone();
                row[side].as_array_mut().unwrap().resize(len, Value::Null);
                assert!(compare(EPOCH, &[row]).is_none());
            }
        }
    }

    #[test]
    fn reject_matching_invalid_digests_and_invalid_numbers_on_either_side() {
        let good = pair(1, 3, 1, 1, 1);
        for col in [0, 1] {
            for bad in [
                "A".repeat(64),
                "a".repeat(63),
                "a".repeat(65),
                "g".repeat(64),
            ] {
                let mut row = good.clone();
                row[1][col] = json!(bad);
                row[2][col] = json!(bad);
                assert!(compare(EPOCH, &[row]).is_none());
            }
        }
        for (side, col) in [(1, 2), (1, 3), (2, 2), (2, 3)] {
            for bad in [
                json!(0),
                json!(-1),
                json!(1.0),
                json!("1"),
                json!(MAX_INPUT + 1),
                json!(u64::MAX),
                Value::Null,
            ] {
                let mut row = good.clone();
                row[side][col] = bad;
                assert!(compare(EPOCH, &[row]).is_none());
            }
        }
    }
}
