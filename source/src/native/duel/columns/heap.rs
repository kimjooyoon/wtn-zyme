use super::{Case, Command, Path, Result, Value, check, hash, json, launch, program, resident};
use crate::record::{digest, record};
use std::fs;

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/columns/heap.rs";

pub(in crate::native::duel) const PROOF: (&str, &[u8]) = (
    "proof/ledger/heap.smt2",
    include_bytes!("../../../../../proof/ledger/heap.smt2"),
);

fn measure(bin: &Path, root: &Path, request: &[u8], answer: &[u8]) -> Result<Value> {
    let result = launch::capture(Command::new(bin), root, request, 65536)?;
    check(
        result.status.success() && result.stderr.is_empty(),
        "heap_exit",
    )?;
    let v = record(&result.stdout)?;
    let [input, reply, rows] = v.as_array().ok_or("heap_record")?.as_slice() else {
        return Err("heap_fields".into());
    };
    check(
        input == &hash(request) && reply == &hash(answer),
        "heap_identity",
    )?;
    Ok(rows.clone())
}

pub(super) fn collect(cases: &[Case]) -> Result<Value> {
    let bin = super::super::path("ZYME_HEAP")?;
    let before = hash(&fs::read(&bin)?);
    let root = launch::fresh(b"")?;
    let mut series = vec![];
    for c in cases {
        let [a, b] = &c.prepared.input;
        let run = |input: &[u8]| {
            measure(&bin, &root.0, input, &c.answer).map_err(|e| format!("heap/{}/{e}", c.spec[0]))
        };
        let left = run(a)?;
        let right = if a == b { Value::Null } else { run(b)? };
        series.push([left, right]);
    }
    launch::image(&root.0, b"")?;
    check(before == hash(&fs::read(&bin)?), "heap_changed")?;
    Ok(json!([before, series, hash(PROOF.1)]))
}

fn check_arm(spec: &Value, arm: usize, rows: &Value) -> Result<([u64; 3], Vec<u64>)> {
    let list = rows.as_array().ok_or("heap_array")?;
    let choices: [usize; 3] = serde_json::from_value(spec[2].clone())?;
    check(
        (1..=512).contains(&list.len()) && list.len() == choices.iter().sum::<usize>(),
        "heap_count",
    )?;
    let mut total = [0u64; 2];
    let mut maximum = [0u64; 3];
    let mut lengths = vec![];
    for entry in list {
        let [input, output, peak, held]: [u64; 4] = serde_json::from_value(entry.clone())?;
        check(
            (1..=262208).contains(&input)
                && (1..=262144).contains(&output)
                && output <= held
                && held <= peak
                && peak <= 1 << 30,
            "heap_bounds",
        )?;
        lengths.push(output);
        total[0] += input + 1;
        total[1] += output + 1;
        maximum[0] = maximum[0].max(peak);
        maximum[1] = maximum[1].max(held);
        maximum[2] = maximum[2].max(input + peak);
    }
    check(
        spec[3][arm] == total[0] && spec[3][2] == total[1],
        "heap_bytes",
    )?;
    Ok((maximum, lengths))
}

pub(super) fn summarize(spec: &Value, data: &Value) -> Result<[[u64; 3]; 2]> {
    let [a, b] = data.as_array().ok_or("heap_pair")?.as_slice() else {
        return Err("heap_arms".into());
    };
    check((spec[4][0] == spec[4][1]) == b.is_null(), "heap_reuse")?;
    let (before, left) = check_arm(spec, 0, a)?;
    let (after, right) = check_arm(spec, 1, if b.is_null() { a } else { b })?;
    check(left == right, "heap_output")?;
    Ok([before, after])
}

pub(super) fn pages(data: &Value, specs: &Value) -> Result<Vec<Value>> {
    let [tool, series, proof] = data.as_array().ok_or("heap_data")?.as_slice() else {
        return Err("heap_header".into());
    };
    let series = series.as_array().ok_or("heap_series")?;
    let specs = specs.as_array().ok_or("heap_specs")?;
    check(
        digest(tool)
            && *proof == hash(PROOF.1)
            && series.len() == specs.len()
            && !series.is_empty(),
        "heap_version",
    )?;
    let mut out = vec![Value::Null];
    let mut comparison = [[0usize; 3]; 3];
    let mut changed = 0;
    let mut page_count = 0;
    for (i, (s, p)) in specs.iter().zip(series).enumerate() {
        let [a, b] = summarize(s, p)?;
        let subject = format!("resident/{}", hash(&serde_json::to_vec(s)?));
        page_count += p[0].as_array().ok_or("heap_rows")?.len();
        if !p[1].is_null() {
            changed += 1;
            for j in 0..3 {
                let k = if b[j] < a[j] {
                    0
                } else if b[j] == a[j] {
                    1
                } else {
                    2
                };
                comparison[j][k] += 1;
            }
        }
        out.push(
            json!(["heap",s[0],s[1],[a,b],format!("/ledger/raw/columns/5/1/{i}"),subject,
            {"rows":p,"reuse":p[1].is_null(),"dispatch":false,"promote":false}]),
        );
    }
    out[0] = json!(["heap","summary",{"steps":specs.len(),"pages":page_count,"changed":changed,
      "versus":["min71_106","min71_106_109"],"max_per_page_B":["live_heap_delta","held_answer","input_plus_live_heap_delta"],
      "sample_B":["input_without_lf","output_without_lf","live_heap_delta","held_answer"],
      "scope":"rust_global_alloc_requested","rss":false,"warmup":1,"exact_replays":2,"release_delta":0,
      "order":["lower","equal","higher"],"counts":comparison,"meter":tool,"slot_proof":proof,
      "next":["work",["heap","id"]],"dispatch":false,"promote":false}]);
    Ok(out)
}

pub(in crate::native) fn probe(bin: &Path) -> Result<Value> {
    let cases = program::build(bin)?.cases;
    let (design, specs) = resident::prepare(&cases)?;
    let raw = collect(&cases)?;
    Ok(json!({"design":design,"heap":pages(&raw,&json!(specs))?}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heap_pair_requires_same_answer_on_each_page_and_bound_extents() {
        let spec = json!(["subject", 780, [0, 1, 1], [27, 23, 18], ["a", "b", "out"]]);
        let pair = json!([
            [[10, 9, 19, 12], [15, 7, 17, 8]],
            [[7, 9, 18, 12], [14, 7, 17, 8]]
        ]);
        assert_eq!(
            summarize(&spec, &pair).unwrap(),
            [[19, 12, 32], [18, 12, 31]]
        );
        for bad in [
            Value::Null,
            json!([[22, 17, 25, 20]]),
            json!([[7, 7, 18, 8], [14, 9, 17, 12]]),
            json!([[7, 9, 11, 12], [14, 7, 17, 8]]),
            json!([[7, 9, 18, 8], [14, 7, 17, 8]]),
            json!([[8, 9, 18, 12], [14, 7, 17, 8]]),
        ] {
            assert!(summarize(&spec, &json!([pair[0], bad])).is_err());
        }
        let repeated = json!(["subject", 780, [0, 1, 1], [27, 27, 18], ["a", "a", "out"]]);
        assert!(summarize(&repeated, &json!([pair[0], pair[0]])).is_err());
        assert_eq!(
            summarize(&repeated, &json!([pair[0], null])).unwrap(),
            [[19, 12, 32]; 2]
        );
        let raw = json!([hash(b"heap"), [pair], hash(PROOF.1)]);
        let specs = json!([spec]);
        assert!(pages(&raw, &specs).is_ok());
        for bad in [
            json!([raw[0], raw[1]]),
            json!([raw[0], raw[1], hash(b"")]),
            json!([raw[0], [pair, pair], raw[2]]),
            json!([null, raw[1], raw[2]]),
        ] {
            assert!(pages(&bad, &specs).is_err());
        }
    }
}
