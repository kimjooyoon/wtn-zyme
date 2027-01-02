use super::*;
use wtn_zyme::origins::{Index, Matches, Rows};

#[path = "../../tests/original/origins.rs"]
mod oracle;
use oracle::History;

const REQUESTS: usize = 256;
const STREAM: [&str; 2] = ["wtn", "scatter"];
const REUSED: [&str; 3] = ["wtn_rows", "index", "packed"];
type Answer = std::result::Result<Matches, Fault>;
type Patterns = Vec<Vec<u8>>;

fn prepare(trace: &Trace) -> [History; 65] {
    let mut rows = [History::new(trace, 0); 65];
    for (id, row) in rows[1..trace.points().len()].iter_mut().enumerate() {
        *row = History::new(trace, id + 1);
    }
    rows
}

fn evaluate(t: &Trace, patterns: &Patterns, cached: bool, arm: usize, out: &mut [Answer]) {
    let seeds = t.points().len();
    match (cached, arm) {
        (false, 0) => {
            for (slot, p) in out.iter_mut().zip(patterns) {
                let trace = black_box(t);
                *slot = Ok(oracle::enumerate(
                    (0..seeds).map(|i| History::new(trace, i)),
                    black_box(p),
                ));
            }
        }
        (false, 1) => {
            for (slot, p) in out.iter_mut().zip(patterns) {
                *slot = black_box(t).origins(black_box(p));
            }
        }
        (true, 0) => {
            let rows = prepare(black_box(t));
            for (slot, p) in out.iter_mut().zip(patterns) {
                *slot = Ok(oracle::enumerate(
                    black_box(&rows[..seeds]).iter().copied(),
                    black_box(p),
                ));
            }
        }
        (true, 1) => {
            let index = black_box(t).origin_index();
            for (slot, p) in out.iter_mut().zip(patterns) {
                *slot = black_box(&index).query(black_box(p));
            }
        }
        (true, 2) => {
            let rows = black_box(t).origin_rows();
            for (slot, p) in out.iter_mut().zip(patterns) {
                *slot = black_box(&rows).query(black_box(p));
            }
        }
        _ => unreachable!(),
    }
    black_box(out);
}

fn reference(t: &Trace, patterns: &Patterns) -> Result<Vec<Answer>> {
    let mut expected = vec![Err((31, 0)); patterns.len()];
    evaluate(t, patterns, false, 0, &mut expected);
    if expected.iter().any(Answer::is_err) {
        return Err("origin_reference".into());
    }
    Ok(expected)
}

type Sample = fn(&Trace, &Patterns, bool, usize, &mut [Answer]) -> Result<(u64, usize)>;

fn timed(
    t: &Trace,
    patterns: &Patterns,
    cached: bool,
    arm: usize,
    out: &mut [Answer],
) -> Result<(u64, usize)> {
    let base = meter::reset();
    let clock = Instant::now();
    evaluate(t, patterns, cached, arm, out);
    let elapsed = clock.elapsed().as_nanos().try_into()?;
    let peak = meter::peak(base);
    if meter::reset() != base {
        return Err("origin_heap".into());
    }
    Ok((elapsed, peak))
}

fn choose(
    t: &Trace,
    patterns: &Patterns,
    cached: bool,
    expected: &[Answer],
    measure: Sample,
) -> Result<(usize, Value)> {
    let mut out = vec![Err((31, 0)); patterns.len()];
    let sample = |arm| {
        out.fill(Err((31, usize::MAX)));
        let measurement = measure(t, patterns, cached, arm, &mut out)?;
        if out != expected {
            return Err("origin_sample".into());
        }
        Ok(measurement)
    };
    if cached {
        against_reference(&sample_series(sample)?, REUSED)
    } else {
        against_reference(&sample_series(sample)?, STREAM)
    }
}

fn bank(t: &Trace) -> Patterns {
    let stop = t.events().iter().position(|e| e[2] != 0);
    let n = stop.unwrap_or(t.events().len());
    let rows = prepare(t);
    let mut bits = 0x27fc5a53u32;
    (0..REQUESTS)
        .map(|i| {
            let mut p = rows[i % t.points().len()].codes[..n].to_vec();
            for byte in &mut p {
                bits = bits.wrapping_mul(1664525).wrapping_add(1013904223);
                if i == 0 || bits >> 30 == 0 {
                    *byte = b'.';
                }
            }
            if n != 0 && i % 4 == 3 {
                let j = i % n;
                p[j] = b'1' + (i % 7) as u8;
            }
            if stop.is_some() {
                p.push(b'?');
            }
            p
        })
        .collect()
}

fn summarize(
    t: &Trace,
    patterns: &Patterns,
    cached: bool,
    expected: &[Answer],
    measure: Sample,
) -> Result<Value> {
    let (chosen, rows) = choose(t, patterns, cached, expected, measure)?;
    let mut out = vec![Err((31, 0)); patterns.len()];
    evaluate(t, patterns, cached, chosen, &mut out);
    if out != expected {
        return Err("origin_selection".into());
    }
    Ok(json!({"executed":rows[chosen]["arm"],"rows":rows,"equivalent":true}))
}

fn commitment(expected: &[Answer]) -> Result<(String, [usize; 3])> {
    let mut replies = Sha256::new();
    let mut counts = [0usize; 3];
    for r in expected {
        let m = r.map_err(|_| "origin_invalid")?;
        counts[if m.first_empty.is_some() {
            0
        } else if m.unknown.is_some() {
            1
        } else {
            2
        }] += 1;
        replies.update(m.starts.to_le_bytes());
        replies.update(m.ends.to_le_bytes());
        replies.update([m.first_empty.unwrap_or(255)]);
        replies.update(m.unknown.unwrap_or([255; 3]));
    }
    Ok((hex::encode(replies.finalize()), counts))
}

fn report(name: &str, v: Value) -> Result<Value> {
    let t = Trace::parse(&v[0], &v[1], &v[2]).map_err(|_| "origin_trace")?;
    let patterns = bank(&t);
    let expected = reference(&t, &patterns)?;
    let (digest, counts) = commitment(&expected)?;
    Ok(
        json!({"case":name,"input":sha(&serde_json::to_vec(&v)?),"seeds":t.points().len(),
        "patterns":sha(&serde_json::to_vec(&patterns)?),
        "distinct":patterns.iter().collect::<std::collections::BTreeSet<_>>().len(),
        "output":digest,"empty_unknown_known":counts,
        "direct":summarize(&t,&patterns,false,&expected,timed)?,
        "reused":summarize(&t,&patterns,true,&expected,timed)?}),
    )
}

pub(super) fn suite() -> Result<Value> {
    let cases = workloads()
        .into_iter()
        .map(|(k, v)| report(k, v))
        .collect::<Result<Vec<_>>>()?;
    let table = [[2, 1, 1, 2, 0, 3, 1]];
    let single = one(&json!([
        "pq_floor_match",
        table,
        [[0, 1, 1], [1, 1, 0]],
        "?"
    ]))?;
    let batch = one(&json!([
        "pq_floor_match",
        [table, [[1, 1, 0], [0, 1, 1]], ["1?", "6?"]]
    ]))?;
    if single["output"]["unknown"] != json!([0, 0, 1])
        || batch["empty_unknown_known"] != json!([1, 1, 0])
    {
        return Err("origin_request".into());
    }
    Ok(
        json!({"scope":"all_starts_partial_observations","queries":REQUESTS,
        "preparations_per_sample":{"direct":REQUESTS,"reused":1},
        "inline_B":{"wtn_rows":size_of::<[History;65]>(),"index":size_of::<Index>(),"packed":size_of::<Rows>()},
        "memory_1000x":null,"rss":null,"cases":cases,"requests":[single,batch]}),
    )
}

pub(super) fn one(input: &Value) -> Result<Value> {
    request(input, timed)
}

fn request(input: &Value, measure: Sample) -> Result<Value> {
    let (table, steps, observed) = match input.as_array().ok_or("origin")?.as_slice() {
        [_, table, steps, observed] => (table, steps, observed),
        [_, Value::Array(args)] if args.len() == 3 => (&args[0], &args[1], &args[2]),
        _ => return Err("origin".into()),
    };
    let t = Trace::parse(&json!(0), table, steps).map_err(|_| "origin_trace")?;
    if let Some(requests) = observed.as_array() {
        if !(2..=128).contains(&requests.len()) {
            return Err("origin_count".into());
        }
        let mut patterns = Vec::with_capacity(requests.len());
        for request in requests {
            let p = request.as_str().ok_or("origin_token")?.as_bytes();
            t.origins(p).map_err(|_| "origin_shape")?;
            patterns.push(p.to_vec());
        }
        let expected = reference(&t, &patterns)?;
        let (digest, counts) = commitment(&expected)?;
        let r = summarize(&t, &patterns, true, &expected, measure)?;
        let holds = r["rows"]
            .as_array()
            .ok_or("rows")?
            .iter()
            .skip(1)
            .map(|x| &x["hold"])
            .collect::<Vec<_>>();
        return Ok(
            json!({"v":1,"engine":r["executed"],"candidates":&REUSED[1..],"hold":holds,
            "input":sha(&serde_json::to_vec(input)?),"output":digest,"empty_unknown_known":counts,
            "proof":proof_pin()?,"scope":"synthetic","current":null,"retry":false,
            "dispatch":false,"promote":false,"authority":[]}),
        );
    }
    let p = observed.as_str().ok_or("origin_token")?.as_bytes();
    t.origins(p).map_err(|_| "origin_shape")?;
    let patterns = vec![p.to_vec(); REQUESTS];
    let expected = reference(&t, &patterns)?;
    let (picked, rows) = choose(&t, &patterns, false, &expected, measure)?;
    let mut out = [Err((31, 0))];
    evaluate(&t, &patterns, false, picked, &mut out);
    if out[0] != expected[0] {
        return Err("origin_replay".into());
    }
    Ok(
        json!({"v":1,"engine":STREAM[picked],"hold":rows[1]["hold"],"proof":proof_pin()?,
        "p95_1000x":rows[picked]["p95_1000x"],"memory_1000x":null,
        "output":out[0].map_err(|_|"origin_result")?.view(),
        "dispatch":false,"promote":false,"authority":[]}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tied(
        t: &Trace,
        p: &Patterns,
        cached: bool,
        arm: usize,
        out: &mut [Answer],
    ) -> Result<(u64, usize)> {
        evaluate(t, p, cached, arm, out);
        Ok((1, 0))
    }

    fn untimed(input: &Value) -> Result<Value> {
        request(input, tied)
    }

    #[test]
    fn all_direct_and_reused_answers_including_conflicts_match() {
        for (_, v) in workloads() {
            let t = Trace::parse(&v[0], &v[1], &v[2]).unwrap();
            let patterns = bank(&t);
            assert_eq!(
                patterns
                    .iter()
                    .collect::<std::collections::BTreeSet<_>>()
                    .len(),
                REQUESTS
            );
            let expected = reference(&t, &patterns).unwrap();
            assert!(expected.iter().any(|x| x.unwrap().first_empty.is_some()));
            assert!(expected.iter().any(|x| x.unwrap().starts != 0));
            for reuse in [false, true] {
                for arm in 0..if reuse { REUSED.len() } else { STREAM.len() } {
                    let mut out = vec![Err((31, 0)); REQUESTS];
                    evaluate(&t, &patterns, reuse, arm, &mut out);
                    assert_eq!(out, expected);
                }
            }
            let mut wrong = expected;
            wrong[0].as_mut().unwrap().starts ^= 1;
            assert_eq!(
                choose(&t, &patterns, true, &wrong, tied)
                    .unwrap_err()
                    .to_string(),
                "origin_sample"
            );
        }
    }

    #[test]
    fn ordered_batch_commits_to_all_results_including_unknowns() {
        let table = json!([[2, 1, 1, 2, 0, 3, 1]]);
        let query = |patterns: Value| {
            untimed(&json!([
                "pq_floor_match",
                [table, [[1, 1, 0], [0, 1, 1]], patterns]
            ]))
        };
        for bad in [
            json!([]),
            json!(["1?"]),
            json!(vec!["1?"; 129]),
            json!(["1?", "6."]),
            json!(["1?", 0]),
        ] {
            assert!(query(bad).is_err());
        }
        let a = query(json!(["1?", "6?"])).unwrap();
        let b = query(json!(["6?", "1?"])).unwrap();
        assert_eq!(a["engine"], REUSED[0]);
        assert_eq!(a["hold"], json!(["duplicate", "duplicate"]));
        assert_ne!(a["output"], b["output"]);
        assert_ne!(a["input"], b["input"]);
        assert_eq!(a["empty_unknown_known"], json!([1, 1, 0]));
        assert_eq!(a["dispatch"], false);
        assert_eq!(a["retry"], false);
        assert!(a.to_string().len() <= 512);
        assert_eq!(
            query(json!(vec!["1?"; 128])).unwrap()["empty_unknown_known"],
            json!([0, 128, 0])
        );
    }

    #[test]
    fn explicit_one_rejects_dropped_barriers_and_ignores_no_suffix_input() {
        let table = json!([[2, 1, 1, 2, 0, 3, 1]]);
        for pattern in [".", "?1", "1", ""] {
            assert!(
                untimed(&json!([
                    "pq_floor_match",
                    table,
                    [[0, 1, 1], [1, 1, 0]],
                    pattern
                ]))
                .is_err()
            );
        }
        let r = untimed(&json!([
            "pq_floor_match",
            table,
            [[0, 1, 1], [1, 1, 0]],
            "?"
        ]))
        .unwrap();
        assert_eq!(r["output"]["unknown"], json!([0, 0, 1]));
        assert_eq!(r["engine"], STREAM[0]);
        assert_eq!(r["hold"], "duplicate");
        assert_eq!(r["dispatch"], false);
        assert!(r.to_string().len() <= 512);
        let v = json!(["pq_floor_match", table, [[0, 1, 1]], "?"]);
        assert_eq!(
            request(&v, |_, _, _, _, _| Err("origin_heap".into()))
                .unwrap_err()
                .to_string(),
            "origin_heap"
        );
    }
}
