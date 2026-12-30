use super::{Result, replies};
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub(super) mod ranked;
mod vectors;

const TASKS: usize = 220;
const ROWS: usize = 512;
const BYTES: usize = 262144;
const MIXED: &[usize] = &[5, 151, 4, 221, 5, 6, 222, 151, 223, 221, 4, 5];

pub(super) fn cases(vectors: &[u8]) -> Result<Vec<Value>> {
    vectors::expand(vectors)
}

fn batch(c: &[Value], ranks: &[usize]) -> Result<(Value, Value)> {
    if !(1..=ROWS).contains(&ranks.len()) {
        return Err("batch_size".into());
    }
    let mut rows = Vec::with_capacity(ranks.len());
    let mut data = Vec::with_capacity(ranks.len());
    let mut unique = BTreeSet::new();
    for &rank in ranks {
        let v = rank
            .checked_sub(1)
            .and_then(|i| c.get(i))
            .ok_or("batch_rank")?;
        if v[0] != rank || !v[2].is_string() || !v[3].is_array() || !v[4].is_array() {
            return Err("batch_case".into());
        }
        let row = json!([v[2], v[3]]);
        unique.insert(serde_json::to_vec(&row)?);
        rows.push(row);
        data.push(v[4].clone());
    }
    let request = Value::Array(vec![71.into(), Value::Array(rows)]);
    let answer = Value::Array(vec![71.into(), unique.len().into(), Value::Array(data)]);
    Ok((request, answer))
}

pub(super) fn edge(
    c: &[Value],
    ranks: &[usize],
    input: bool,
    size: usize,
) -> Result<(Value, Value)> {
    let (request, answer) = batch(c, ranks)?;
    let (target, other) = if input {
        (&request[1], &answer)
    } else {
        (&answer, &request[1])
    };
    if serde_json::to_vec(target)?.len() != size || serde_json::to_vec(other)?.len() >= BYTES {
        return Err("bundle_boundary".into());
    }
    Ok((request, if size > BYTES { Value::Null } else { answer }))
}

fn line(bytes: &mut Vec<u8>, value: &Value) -> Result<()> {
    serde_json::to_writer(&mut *bytes, value)?;
    bytes.push(b'\n');
    Ok(())
}

#[derive(Default)]
struct Program {
    bytes: Vec<u8>,
    checks: Vec<(&'static str, Value)>,
}

impl Program {
    fn add(&mut self, label: &'static str, pair: (Value, Value)) -> Result<()> {
        line(&mut self.bytes, &pair.0)?;
        self.checks.push((label, pair.1));
        Ok(())
    }

    fn deny(&mut self, label: &'static str, rows: Value) -> Result<()> {
        self.add(label, (Value::Array(vec![71.into(), rows]), Value::Null))
    }

    fn boundaries(&mut self, c: &[Value]) -> Result<()> {
        let mut input = [222; 64];
        input[63] = 223;
        self.add("input_at", edge(c, &input, true, BYTES)?)?;
        self.add("input_over", edge(c, &[222; 64], true, BYTES + 1)?)?;
        let mut output = [224; 128];
        output[127] = 225;
        self.add("output_at", edge(c, &output, false, BYTES)?)?;
        output[127] = 226;
        self.add("output_over", edge(c, &output, false, BYTES + 1)?)
    }

    fn build(c: &[Value]) -> Result<Self> {
        if c.len() != TASKS + 6 {
            return Err("bundle_cases".into());
        }
        vectors::coverage(&c[..TASKS])?;
        let mut p = Self::default();
        let good = json!([c[156][2], c[156][3]]);
        let path = json!([1, 0, "preview", 2]);
        let handles = json!([{"2":path},"auto"]);
        let scope = json!([[0, path]]);
        let external = json!([2, [[17], [17, 2]]]);
        vectors::frame(&mut p.bytes, 0, json!(["run", c[26][2], c[26][3]]))?;
        p.deny("retained", json!([good, ["body_review", handles]]))?;
        p.deny("host_scope", json!([["body_review", handles, scope]]))?;
        p.deny("outside", json!([good, ["plan_reads", external]]))?;
        let ordered: Vec<_> = (1..=TASKS).collect();
        p.add("ordered", batch(c, &ordered)?)?;
        p.add("mixed", batch(c, MIXED)?)?;
        p.add("single", batch(c, &[5])?)?;
        let full: Vec<_> = (0..ROWS).map(|i| 1 + i % TASKS).collect();
        let (request, answer) = batch(c, &full)?;
        let mut rows = request[1].as_array().ok_or("full_rows")?.clone();
        p.add("full", (request, answer))?;
        p.deny("empty", json!([]))?;
        rows.push(good.clone());
        p.deny("overflow", json!(rows))?;
        rows.pop();
        let mut invalid = json!([c[150][2], c[150][3]]);
        *invalid.pointer_mut("/1/0/0/0").ok_or("bad_last")? = 0.into();
        rows[ROWS - 1] = invalid;
        p.deny("bad_last", Value::Array(rows))?;
        p.deny("unknown", json!([good, ["missing_task", []]]))?;
        p.deny("arguments", json!([[good[0], {}]]))?;
        p.deny("row", json!([good, null]))?;
        p.deny("retained_name", json!([[1, c[26][3]]]))?;
        p.add("trailing", (json!([71, [good], true]), Value::Null))?;
        p.boundaries(c)?;
        for v in &c[..TASKS] {
            let args = v[3].as_array().ok_or("bundle_args")?;
            let mut extra = args.clone();
            extra.push(Value::Null);
            p.deny("extra", json!([good, [v[2], extra]]))?;
            p.deny("missing", json!([[v[2], &args[..args.len() - 1]]]))?;
        }
        p.add("repeat", batch(c, MIXED)?)?;
        vectors::frame(
            &mut p.bytes,
            2,
            json!(["scoped", "body_review", handles, scope]),
        )?;
        vectors::frame(&mut p.bytes, 4, json!(["run", "plan_reads", external]))?;
        vectors::frames(&mut p.bytes, c)?;
        Ok(p)
    }

    fn verify(&self, c: &[Value], got: &[Value], pin: &str) -> Result<Value> {
        let count = self.checks.len();
        if count != 460 || got.len() != count + 3 + 2 * c.len() {
            return Err("bundle_reply_count".into());
        }
        let probes = [&got[0], &got[count + 1], &got[count + 2]];
        vectors::oracle(c, probes, &got[count + 3..])?;
        let mut batches = Vec::new();
        let mut unique_counts = Vec::new();
        let (mut comparisons, mut duplicates, mut extra, mut missing) = (0, 0, 0, 0);
        for (i, (label, want)) in self.checks.iter().enumerate() {
            let result = &got[i + 1];
            if want.is_null() {
                if !refusal(result) {
                    return Err(format!("bundle_expected_rejection_{label}_{i}").into());
                }
                extra += usize::from(*label == "extra");
                missing += usize::from(*label == "missing");
            } else {
                if result != want {
                    return Err(format!("bundle_mismatch_{label}").into());
                }
                let rows = result[2].as_array().ok_or("bundle_rows")?.len();
                let unique = usize::try_from(result[1].as_u64().ok_or("bundle_unique")?)?;
                batches.push(json!({"label":label,"rows":rows,"unique":unique}));
                unique_counts.push(unique);
                comparisons += rows;
                duplicates += rows - unique;
            }
        }
        if extra != TASKS || missing != TASKS || unique_counts != [220, 7, 1, 220, 2, 2, 7] {
            return Err("bundle_coverage".into());
        }
        Ok(json!({
            "v":1,"tasks":TASKS,"vectors":pin,"individual":c.len(),"accepted":batches.len(),
            "comparisons":comparisons,"duplicates":duplicates,"rejected":count-batches.len(),
            "arity":{"extra":extra,"missing":missing},"batches":batches,
            "max_rows":ROWS,"max_bytes":BYTES,"authority":"none",
            "dispatch":false,"retry":false,"promote":false
        }))
    }
}

fn refusal(v: &Value) -> bool {
    v.as_array().is_some_and(|row| row.len() == 3)
        && v[0] == -1
        && v[1].as_u64().is_some_and(|n| n > 0)
        && v[2].is_u64()
}

pub(super) fn verify(
    c: &[Value],
    run: impl Fn(&[u8]) -> Result<Vec<u8>>,
    pin: &str,
) -> Result<Value> {
    let program = Program::build(c)?;
    let got = replies(&run(&program.bytes)?)?;
    program.verify(c, &got, pin)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_cases_and_boundaries() -> Result<()> {
        let mut c = cases(include_bytes!("../../../ci/vectors.jsonl"))?;
        assert_eq!(c.len(), 226);
        let p = Program::build(&c)?;
        assert_eq!(p.bytes.iter().filter(|&&b| b == b'\n').count(), 915);
        assert_eq!(p.checks.len(), 460);
        assert_eq!(p.checks[4].1, p.checks[459].1);
        assert_eq!(p.checks[4].1[1], 7);
        assert_eq!(p.checks[15].1[1], 2);
        assert!(p.checks[16].1.is_null());
        assert_eq!(serde_json::to_vec(&p.checks[17].1)?.len(), BYTES);
        assert!(p.checks[18].1.is_null());
        assert!(edge(&c, &[222; 64], true, BYTES).is_err());
        assert!(batch(&c, &[0]).is_err());
        assert!(batch(&c, &[227]).is_err());
        c.swap(0, 1);
        assert!(Program::build(&c).is_err());
        Ok(())
    }

    #[test]
    fn rejection_shape() {
        assert!(refusal(&json!([-1, 4, 0])));
        for invalid in [
            json!([-1, 0, 0]),
            json!([-1, 4, -1]),
            json!([-1, 4, 0, null]),
            json!([71, 1, []]),
        ] {
            assert!(!refusal(&invalid));
        }
    }
}
