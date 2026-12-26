use super::{OnceLock, R, Value, hash, json, list, n, pin, schema};
use crate::library::Bank;
use sha2::{Digest, Sha256};

macro_rules! order {
    ($file:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/ecosystem/equivalence/order/received.",
            $file,
            ".json"
        ))
    };
}

pub mod purchase;

fn parse(data: &str) -> R<Value> {
    serde_json::from_str(data).map_err(|_| (27, 0))
}

fn clock() -> R<Value> {
    Ok(parse(order!("cases"))?["clock"].take())
}

fn keys() -> R<&'static [Value]> {
    list(&schema()["choose"][3])
}

fn put(nodes: &mut Vec<Value>, op: Value) -> usize {
    let index = nodes.len();
    nodes.push(op);
    index
}

pub(super) fn job() -> R<Value> {
    let clock = clock()?;
    let goals = list(&clock["goal"])?;
    let metrics = list(&schema()["metrics"])?;
    let mut nodes = (0..8).map(|i| json!([10, i])).collect::<Vec<_>>();
    let one = put(&mut nodes, json!([1, 1]));
    let scale = put(&mut nodes, json!([1, 10000]));
    let mut safe = None;
    let mut outputs = [None, None];
    for (i, key) in keys()?.iter().enumerate() {
        let row = metrics.iter().find(|m| m[0] == *key).ok_or((27, i))?;
        let tol = put(&mut nodes, json!([1, row[5]]));
        let goal = put(&mut nodes, json!([1, goals[i.min(2)]]));
        let weight = put(&mut nodes, json!([1, 1u64 << i]));
        let (a, b) = (i * 2, i * 2 + 1);
        let within = put(&mut nodes, json!([35, a, b]));
        safe = Some(match safe {
            None => within,
            Some(prev) => put(&mut nodes, json!([41, prev, within])),
        });
        let delta = put(&mut nodes, json!([43, a, b]));
        let change = put(&mut nodes, json!([34, delta, scale]));
        let margin = put(&mut nodes, json!([34, a, tol]));
        let threshold = put(&mut nodes, json!([32, margin, one]));
        let improved = put(&mut nodes, json!([35, change, threshold]));
        let ratio = put(&mut nodes, json!([38, a, b]));
        let met = put(&mut nodes, json!([35, ratio, goal]));
        for (sum, test) in outputs.iter_mut().zip([improved, met]) {
            let bit = put(&mut nodes, json!([45, test, weight]));
            *sum = Some(match sum {
                None => bit,
                Some(prev) => put(&mut nodes, json!([32, prev, bit])),
            });
        }
    }
    let selected = put(&mut nodes, json!([45, safe, outputs[0]]));
    nodes.push(json!([48, selected]));
    nodes.push(json!([48, outputs[1]]));
    Ok(json!([1, 0, [], nodes]))
}

struct Sample {
    mode: u64,
    index: usize,
    orders: u64,
    state: Value,
    chosen: u64,
    reached: u64,
    veto: Vec<u64>,
    values: Vec<Value>,
    reply: u64,
    scope: String,
    trace: Vec<Value>,
    resolved: bool,
    fragile: u64,
    sequence: Option<purchase::Evidence>,
}

struct Trials {
    samples: Vec<Sample>,
    program: String,
    record: Value,
}

fn positive(v: &Value) -> R<u64> {
    let x = n(v)?;
    if x == 0 || x > u64::MAX / 10000 {
        return Err((27, 0));
    }
    Ok(x)
}

fn trace(m: &Value, clock: &Value) -> R<(Vec<Value>, u64)> {
    if list(&m["pair"])?.len() != 4
        || list(&m["pair"])?.iter().any(|v| !pin(v, 64))
        || !pin(&m["raw"], 64)
        || list(&m["samples"])?.len() != 2
    {
        return Err((31, 0));
    }
    let mut out = vec![json!(["pair", m["pair"], m["raw"]])];
    let mut fragile = 0;
    for (j, (metric, count, medians)) in [(520, "runs", "ns"), (521, "rss", "rss")]
        .into_iter()
        .enumerate()
    {
        let series = list(&m["samples"][j])?;
        let len = series.len();
        if len % 2 == 0 || clock[count] != len {
            return Err((31, j));
        }
        let mut samples = [Vec::with_capacity(len), Vec::with_capacity(len)];
        let tolerance = n(&list(&schema()["metrics"])?
            .iter()
            .find(|row| row[0] == metric)
            .ok_or((27, j))?[5])?;
        let mut wins = 0;
        for (i, row) in series.iter().enumerate() {
            let [first, x, y] = list(row)? else {
                return Err((31, i));
            };
            if *first != i % 2 {
                return Err((31, i));
            }
            let (a, b) = if i % 2 == 0 {
                (positive(x)?, positive(y)?)
            } else {
                (positive(y)?, positive(x)?)
            };
            samples[0].push(a);
            samples[1].push(b);
            wins += usize::from(a.saturating_sub(b) * 10000 > a * tolerance);
        }
        let mut mad = [0; 2];
        for (k, values) in samples.iter_mut().enumerate() {
            values.sort_unstable();
            let median = values[len / 2];
            if m[medians][k] != median {
                return Err((31, k));
            }
            for v in values.iter_mut() {
                *v = v.abs_diff(median);
            }
            values.sort_unstable();
            mad[k] = values[len / 2];
        }
        let persistent = 2 * wins > len + 1;
        if !persistent {
            fragile |= 1 << j;
        }
        out.push(json!([
            "mad", metric, mad, wins, len, tolerance, persistent
        ]));
    }
    for (metric, sequence) in [520, 521].into_iter().zip(list(&m["samples"])?) {
        for (i, row) in list(sequence)?.iter().enumerate() {
            out.push(json!([metric, i, row]));
        }
    }
    Ok((out, fragile))
}

fn resolved_peak(m: &Value, history: &mut Vec<Value>) -> R<bool> {
    if m.get("idle").is_none() && m.get("above_idle").is_none() {
        return Ok(false);
    }
    let idle = list(&m["idle"])?;
    let rss = list(&m["samples"][1])?;
    if idle.is_empty() || idle.len() != rss.len() {
        return Err((31, 0));
    }
    let (mut bound, mut peak) = (0, u64::MAX);
    for (i, row) in idle.iter().enumerate() {
        let [first, x, y] = list(row)? else {
            return Err((31, i));
        };
        if *first != i % 2 {
            return Err((31, i));
        }
        bound = bound.max(positive(x)?).max(positive(y)?);
        peak = peak.min(positive(&rss[i][1])?).min(positive(&rss[i][2])?);
    }
    if m["above_idle"] != (peak > bound) {
        return Err((31, 1));
    }
    history.push(json!(["launch_peak", 521, peak, bound, idle]));
    Ok(peak > bound)
}

include!("choice/history.rs");
fn same_work(previous: &Value, current: &Value) -> bool {
    previous["raw"] == current["raw"]
        && [0, 2, 3]
            .into_iter()
            .all(|i| previous["pair"][i] == current["pair"][i])
        && [0, 2, 4]
            .into_iter()
            .all(|i| previous["size"][i] == current["size"][i])
}

include!("choice/decision.rs");
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paired_trace_uses_the_original_side_and_requires_support_after_one_omission() {
        let raw = parse(include_str!("confirmation.json")).unwrap();
        let mut row = raw[1]["batch"][4][0][4]["metrics"][0].clone();
        let clock = clock().unwrap();
        let k = n(&clock["runs"]).unwrap() as usize;
        for wins in 0..=k {
            row["samples"][0] = Value::Array(
                (0..k)
                    .map(|i| {
                        let candidate = if i < wins { 96 } else { 97 };
                        if i % 2 == 0 {
                            json!([0, 100, candidate])
                        } else {
                            json!([1, candidate, 100])
                        }
                    })
                    .collect(),
            );
            row["ns"] = json!([100, if wins > k / 2 { 96 } else { 97 }]);
            let (rows, fragile) = trace(&row, &clock).unwrap();
            assert_eq!(rows[1][3], wins);
            let stable = (0..k).all(|drop| (wins - usize::from(drop < wins)) * 2 > k - 1);
            assert_eq!(fragile & 1 == 0, stable);
        }
        row["ns"][0] = json!(10);
        assert!(trace(&row, &clock).is_err());
        row["ns"][0] = json!(100);
        row["samples"][0][1][0] = json!(0);
        assert!(trace(&row, &clock).is_err());
    }

    #[test]
    fn launcher_peak_is_a_control_and_cannot_be_subtracted() {
        let mut result = vec![];
        let mut e = json!({"samples":[[],[[0,12,15],[1,12,14],[0,13,20]]]});
        assert!(!resolved_peak(&e, &mut result).unwrap());
        e["idle"] = json!([[0, 10, 11], [1, 8, 8], [0, 7, 9]]);
        e["above_idle"] = json!(true);
        assert!(resolved_peak(&e, &mut result).unwrap());
        e["idle"][1][2] = json!(12);
        assert!(resolved_peak(&e, &mut result).is_err());
        e["above_idle"] = json!(false);
        assert!(!resolved_peak(&e, &mut result).unwrap());
    }

    #[test]
    fn session_equivalence_preserves_inputs_results_and_ledger_across_encodings() {
        let data = parse(include_str!("confirmation.json")).unwrap();
        let metrics = |index: usize| &data[index]["batch"][4][0][4]["metrics"];
        for i in 0..2 {
            let session = &metrics(1)[i];
            let batch = &metrics(2)[i];
            assert!(same_work(session, batch));
            assert_ne!(session["pair"][1], batch["pair"][1]);
            for path in [
                "/raw", "/pair/0", "/pair/2", "/pair/3", "/size/0", "/size/2", "/size/4",
            ] {
                let mut altered = batch.clone();
                *altered.pointer_mut(path).unwrap() = Value::Null;
                assert!(!same_work(session, &altered), "{path}");
            }
        }
        let mut groups = vec![read(&data[2]).unwrap()];
        assert!(bind_sequence(&[data[2].clone()], &mut groups).is_err());
    }

    #[test]
    fn mismatched_producer_scope_or_receipt_cannot_supply_a_preference() {
        let good = parse(include_str!("confirmation.json")).unwrap()[0].take();
        assert!(read(&good).is_ok());
        for path in [
            "/source/0",
            "/batch/1",
            "/batch/2/4/0/1/0",
            "/batch/4/0/1",
            "/batch/4/0/2/2",
            "/batch/4/1/3/3",
            "/batch/4/1/4/policy",
            "/batch/4/1/4/checks/sha256",
            "/batch/4/1/4/metrics/2/ns/1",
            "/batch/4/1/4/metrics/2/met/0",
        ] {
            let mut changed = good.clone();
            *changed.pointer_mut(path).unwrap() = json!(0);
            assert!(read(&changed).is_err(), "{path}");
        }
    }
}
