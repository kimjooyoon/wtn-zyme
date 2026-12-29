use super::super::{PAIRS, Row, WARM};
use super::{Path, Result, Value, cases, check, hash, json, launch, market, mixtures, observe};
use std::process::Command;

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/review/paired.rs";
type Cost = [u64; 3];
type Sample = (usize, usize, [Cost; 2]);

struct Episode {
    input: Vec<u8>,
    oracle: Value,
    description: Value,
    table: Option<Value>,
}

fn episode(compiled: bool) -> Result<Episode> {
    let seed = cases::cases(32, 139)?;
    let mut rows = Vec::new();
    for stride in [0, 16, 4, 1] {
        rows.extend(mixtures::mix(&seed, stride, 139)?);
    }
    rows.extend(seed);
    let mut description = observe(None, &rows)?;
    let table = compiled
        .then(|| super::tickets::profile(&rows, &mut description))
        .transpose()?;
    let input = serde_json::to_vec(
        &rows
            .iter()
            .map(|r| [&r[0], &r[1], &r[2]])
            .collect::<Vec<_>>(),
    )?;
    let oracle = Value::Array(rows.into_iter().map(|mut r| r[3].take()).collect());
    check(
        description[1] == hash(&input) && description[2] == hash(&serde_json::to_vec(&oracle)?),
        "review_fixture",
    )?;
    Ok(Episode {
        input,
        oracle,
        description,
        table,
    })
}

impl Episode {
    fn cost(&self, response: &Value, arm: usize, [elapsed, peak]: [u64; 2]) -> Result<Cost> {
        let [tickets, reads, bytes, digest, child] =
            response.as_array().ok_or("review_result")?.as_slice()
        else {
            return Err("review_result".into());
        };
        check(
            arm < 2
                && *tickets == self.oracle
                && *reads == self.description[0][arm]
                && *bytes == self.description[0][arm + 2]
                && *digest == self.description[arm + 3],
            "review_equivalence",
        )?;
        let child = child
            .as_u64()
            .filter(|n| *n > 0)
            .ok_or("review_child_peak")?;
        Ok([elapsed, peak, child])
    }
}

pub(super) fn measure(
    meter: &Path,
    wt: &Path,
    image: &[u8],
    input: &[u8],
    verify: impl Fn(&Value, usize, [u64; 2]) -> Result<Cost>,
) -> Result<Value> {
    compare(meter, [wt, wt], image, input, verify)
}

pub(in super::super) fn compare(
    meter: &Path,
    bins: [&Path; 2],
    image: &[u8],
    input: &[u8],
    verify: impl Fn(&Value, usize, [u64; 2]) -> Result<Cost>,
) -> Result<Value> {
    compare_packets(meter, bins, image, [(input, 0), (input, 1)], verify)
}

pub(super) fn compare_packets(
    meter: &Path,
    bins: [&Path; 2],
    image: &[u8],
    packets: [(&[u8], usize); 2],
    verify: impl Fn(&Value, usize, [u64; 2]) -> Result<Cost>,
) -> Result<Value> {
    let mut samples = Vec::with_capacity(PAIRS);
    for n in 0..WARM + PAIRS {
        let order = (n + WARM) % 2;
        let mut costs = [[0; 3]; 2];
        for arm in [order, 1 - order] {
            let (packet, mode) = packets[arm];
            costs[arm] = sample(meter, bins, image, packet, mode, &verify)?;
        }
        if n >= WARM {
            samples.push((n - WARM, order, costs));
        }
    }
    Ok(json!(samples))
}

pub(in super::super) fn sample(
    meter: &Path,
    bins: [&Path; 2],
    image: &[u8],
    input: &[u8],
    arm: usize,
    verify: impl FnOnce(&Value, usize, [u64; 2]) -> Result<Cost>,
) -> Result<Cost> {
    let dir = launch::fresh(image)?;
    let mut cmd = Command::new(meter);
    cmd.arg("1")
        .arg(bins.get(arm).ok_or("sample_arm")?)
        .arg(arm.to_string());
    let out = launch::isolated(cmd, &dir.0, input, 1 << 20)?;
    launch::image(&dir.0, image)?;
    verify(&crate::record::record(&out.stdout)?, arm, out.costs)
}

pub(in super::super) fn collect(meter: &Path, wt: &Path) -> Result<Value> {
    let e = episode(true)?;
    let samples = measure(meter, wt, market::IMAGE, &e.input, |v, arm, cost| {
        e.cost(v, arm, cost)
    })?;
    Ok(json!([e.description, e.input.len(), samples, e.table]))
}

pub(in super::super) fn replay(v: &Value) -> Result<Vec<Row>> {
    let [description, bytes, rows, rest @ ..] = v.as_array().ok_or("review_pairs")?.as_slice()
    else {
        return Err("review_pairs".into());
    };
    let e = episode(!rest.is_empty())?;
    check(
        *description == e.description && *bytes == e.input.len() && rest == e.table.as_slice(),
        "review_identity",
    )?;
    reduce(rows)
}

pub(in super::super) fn reduce(rows: &Value) -> Result<Vec<Row>> {
    let rows = rows
        .as_array()
        .filter(|s| s.len() == PAIRS)
        .ok_or("review_pairs")?;
    let mut result = Vec::with_capacity(PAIRS);
    for (n, row) in rows.iter().enumerate() {
        let (i, first, [a, b]): Sample = serde_json::from_value(row.clone())?;
        check(
            i == n && first == n % 2 && !a.contains(&0) && !b.contains(&0),
            "review_order",
        )?;
        result.push([
            i as u64,
            first as u64,
            a[0],
            a[1].max(a[2]),
            b[0],
            b[1].max(b[2]),
        ]);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_arms_require_exact_tickets_requests_and_peak() -> Result<()> {
        let e = episode(true)?;
        assert_eq!(e.description[0][0], 224);
        assert_eq!(e.description[0][1], 32);
        assert_eq!(e.table.as_ref().unwrap()[3], json!([224, 118, 32]));
        for arm in 0..2 {
            let v = json!([
                e.oracle,
                e.description[0][arm],
                e.description[0][arm + 2],
                e.description[arm + 3],
                99
            ]);
            assert_eq!(e.cost(&v, arm, [10, 20])?, [10, 20, 99]);
            assert!(e.cost(&v, 1 - arm, [10, 20]).is_err());
            for n in 0..5 {
                let mut bad = v.clone();
                bad[n] = json!(0);
                assert!(e.cost(&bad, arm, [10, 20]).is_err());
            }
        }
        Ok(())
    }

    #[test]
    fn timing_trace_preserves_order_and_both_process_peaks() -> Result<()> {
        let e = episode(false)?;
        let costs = (0..PAIRS)
            .map(|i| (i, i % 2, [[1, 2, 3], [4, 5, 2]]))
            .collect::<Vec<_>>();
        let v = json!([e.description, e.input.len(), costs]);
        assert_eq!(replay(&v)?[3], [3, 1, 1, 3, 4, 5]);
        for p in ["/0/1", "/1", "/2/5/1", "/2/3/2/0/2", "/2/30/2/1/0"] {
            let mut bad = v.clone();
            *bad.pointer_mut(p).unwrap() = json!(0);
            assert!(replay(&bad).is_err());
        }
        Ok(())
    }

    #[test]
    fn ticket_counts_and_input_identity_cannot_be_rewritten() -> Result<()> {
        let e = episode(true)?;
        let costs = (0..PAIRS)
            .map(|i| (i, i % 2, [[1, 2, 3], [4, 5, 6]]))
            .collect::<Vec<_>>();
        let original = json!([e.description, e.input.len(), costs, e.table]);
        replay(&original)?;
        for field in [
            "/0/0/1", "/0/4", "/3/0", "/3/1", "/3/2", "/3/3/1", "/3/4/2", "/3/5/0",
        ] {
            let mut bad = original.clone();
            *bad.pointer_mut(field).unwrap() = Value::Null;
            assert!(replay(&bad).is_err(), "{field}");
        }
        let mut dropped = original;
        dropped.as_array_mut().unwrap().pop();
        assert!(replay(&dropped).is_err());
        Ok(())
    }
}
