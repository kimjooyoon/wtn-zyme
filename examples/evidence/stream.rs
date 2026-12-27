use super::host::{digest, line, observe, zyme};
use super::{Value, json};
use wtn_zyme::Agent;

fn measure(name: &str, rows: &[&Value], unique: usize, reps: usize) -> Value {
    let tasks: Vec<_> = rows.iter().map(|v| json!([v[2], v[3]])).collect();
    let results: Vec<_> = rows.iter().map(|v| &v[4]).collect();
    let input = line(&json!([71, tasks]));
    let output = line(&json!([71, unique, results]));
    assert_eq!(
        Agent::stream_bundle(&input).as_deref(),
        output.strip_suffix(b"\n")
    );
    let subject = json!([name, rows.len(), unique, digest(&[&input, &output])]);
    let mut samples = Vec::new();
    for i in 0..reps {
        let mut cost = [[0u64; 2]; 2];
        for (metric, rss) in [false, true].into_iter().enumerate() {
            for side in [i % 2, 1 - i % 2] {
                let (reply, n) = observe(zyme().arg(["22", "0"][side]), &input, rss);
                assert_eq!(reply, output);
                cost[side][metric] = n;
            }
        }
        samples.push(json!([i, i % 2, cost]));
    }
    json!([subject, samples])
}

pub(super) fn run(reps: usize) -> Value {
    let vectors: Vec<Value> = include_str!("../../ci/vectors.jsonl")
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    let all: Vec<_> = vectors.iter().collect();
    let shared: Vec<_> = all
        .iter()
        .copied()
        .chain(all.iter().rev().copied())
        .collect();
    json!([
        measure("all", &all, all.len(), reps),
        measure("shared", &shared, all.len(), reps),
        measure("single", &all[..1], 1, reps)
    ])
}
