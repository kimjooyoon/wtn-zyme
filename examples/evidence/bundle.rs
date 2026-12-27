use super::host::{decode, digest, line, observe, zyme};
use super::{Value, json};

fn collect(profile: &str, rows: &[&Value], n: usize, reps: usize) -> Value {
    let mut individual = Vec::new();
    let mut tasks = Vec::new();
    let mut data = Vec::new();
    for input in rows {
        individual.extend(line(&json!([52,{"call":"task","args":["run",input[2],input[3]],"tokens":4096,"remaining":8192}])));
        tasks.push(json!([input[2], input[3]]));
        data.push(&input[4]);
    }
    let jobs = line(&json!([71, tasks]));
    let inputs = [individual.as_slice(), jobs.as_slice()];
    let subject = json!([
        profile,
        rows.len(),
        n,
        digest(&[inputs[0], inputs[1], &line(&json!(data))])
    ]);
    let mut samples = Vec::new();
    for i in 0..reps {
        let mut cost = [[0u64; 2]; 2];
        for (m, rss) in [false, true].into_iter().enumerate() {
            for side in [i % 2, 1 - i % 2] {
                let (response, x) = observe(zyme().arg("0"), inputs[side], rss);
                assert_eq!(response.last(), Some(&b'\n'));
                let supplied = if side == 0 {
                    response[..response.len() - 1]
                        .split(|&b| b == b'\n')
                        .map(|raw| {
                            let mut v = decode(raw);
                            assert_eq!(v[0], 52);
                            assert!(
                                v[1].get("data").is_some()
                                    && v[1].get("next").is_none()
                                    && v[1].get("fault").is_none()
                            );
                            v[1]["data"].take()
                        })
                        .collect::<Vec<_>>()
                } else {
                    let mut v = decode(&response);
                    assert_eq!(v.as_array().unwrap().len(), 3);
                    assert_eq!(v[0], 71);
                    assert_eq!(v[1], n);
                    std::mem::take(v[2].as_array_mut().unwrap())
                };
                assert!(supplied.iter().eq(data.iter().copied()));
                cost[side][m] = x;
            }
        }
        samples.push(json!([i, i % 2, cost]));
    }
    json!([subject, samples])
}

pub(super) fn run(reps: usize) -> Value {
    let rows: Vec<Value> = include_str!("../../ci/vectors.jsonl")
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    let all: Vec<_> = rows.iter().collect();
    let shared: Vec<_> = all
        .iter()
        .copied()
        .chain(all.iter().rev().copied())
        .collect();
    json!([
        collect("all", &all, all.len(), reps),
        collect("shared", &shared, all.len(), reps),
        collect("single", &all[..1], 1, reps)
    ])
}
