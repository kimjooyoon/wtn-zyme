use serde_json::{Value, json};
use std::{hint::black_box, time::Instant};
use wtn_zyme::Agent;

fn trial(frames: &[Value], grouped: bool) -> (u64, [u64; 10]) {
    let mut agent = Agent::open(None).unwrap();
    let mut elapsed = 0;
    let mut epoch = 0;
    for outer in 0..32 {
        let start = Instant::now();
        for inner in 0..32 {
            let pos = if grouped { outer } else { inner };
            let reply = agent.request(black_box(&frames[pos])).unwrap();
            epoch += 1;
            assert_eq!(reply[1], epoch);
        }
        elapsed += start.elapsed().as_nanos() as u64;
        let last = if grouped { outer } else { 31 };
        assert_eq!(
            agent.request(&json!([9, epoch, [[7]]])).unwrap()[2],
            json!([[7 + last + 1 + 128]])
        );
    }
    let counts = agent.build_stats();
    assert_eq!(counts[4], if grouped { 992 } else { 0 });
    assert_eq!(counts[5] + counts[4], 1024);
    (elapsed, counts)
}

fn main() {
    let frames: Vec<_> = (1u8..=32)
        .map(|i| {
            let mut src = vec![10u8, 0, 128 + i, 32];
            for _ in 0..128 {
                src.extend([129, 32])
            }
            src.push(48);
            json!([0, src])
        })
        .collect();
    let mut values = [[0; 5]; 2];
    let mut counts = [[0; 10]; 2];
    for (i, first) in [0usize, 1, 0, 1, 0].into_iter().enumerate() {
        for j in [first, 1 - first] {
            let (duration, stats) = trial(&frames, j == 1);
            values[j][i] = duration;
            counts[j] = stats;
        }
    }
    let medians = values.map(|mut v| {
        v.sort_unstable();
        v[2]
    });
    println!("{}", json!([1, 1024, medians, counts, values]));
}
