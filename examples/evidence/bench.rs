use super::{Channel, file};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
};

type Sample = [u64; 7];

fn digest(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}
fn median(s: &[Sample], f: impl Fn(&Sample) -> u64) -> u64 {
    let mut times = s.iter().map(f).collect::<Vec<_>>();
    assert_eq!(times.len(), 5);
    times.sort_unstable();
    times[2]
}
fn run_all(v: &Value) -> Vec<u64> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_u64().unwrap())
        .collect()
}
fn verify(c: &mut Channel, z: &str, dir: &Path, plan: &Value, inputs: &[u8], original: &[u8]) {
    let rows = events(inputs);
    let n = rows.len() as u64;
    let ans = c.call(&json!([40, plan[0], plan[1], plan[2], rows]));
    assert_eq!(ans[0], 41);
    assert_eq!(ans[1], json!([]));
    assert_eq!(ans[3], n);
    assert_eq!(ans[4], n);
    assert_eq!(ans[6], plan[2]);
    let log = ans[5].as_array().unwrap();
    assert_eq!(log.len() as u64, n);
    let mut expected = Vec::new();
    let mut data = Vec::new();
    for (i, row) in log.iter().enumerate() {
        assert_eq!(row[0], i);
        assert_eq!(row[1], json!(rows[i]));
        expected.extend((i as u64).to_le_bytes());
        expected.extend(rows[i].iter().flat_map(|x| x.to_le_bytes()));
        let out: Vec<u8> = run_all(&row[2])
            .into_iter()
            .flat_map(u64::to_le_bytes)
            .collect();
        data.extend_from_slice(&out);
        expected.extend(out);
    }
    assert_eq!(ans[2], log.last().unwrap()[2]);
    assert!(original == data);
    let last = run_all(&ans[2]);
    expected.extend(
        [u64::MAX, n, n, 0, last.len() as u64]
            .into_iter()
            .chain(last)
            .flat_map(u64::to_le_bytes),
    );
    fs::write(dir.join("raw"), inputs).unwrap();
    fs::write(dir.join("plan"), serde_json::to_vec(plan).unwrap()).unwrap();
    fs::write(dir.join("bad"), &inputs[..33]).unwrap();
    for (mode, src, valid) in [
        ("13", "plan", true),
        ("16", "image", true),
        ("13", "plan", false),
    ] {
        let input = fs::File::open(dir.join(if valid { "raw" } else { "bad" })).unwrap();
        let result = Command::new(z)
            .arg(mode)
            .arg(dir.join(src))
            .stdin(Stdio::from(input))
            .output()
            .unwrap();
        if valid {
            assert!(result.status.success() && result.stdout == expected);
        } else {
            assert!(!result.status.success());
            assert_eq!(
                serde_json::from_slice::<Value>(&result.stderr).unwrap(),
                json!([9, 1])
            );
        }
    }
}
fn events(data: &[u8]) -> Vec<[u64; 4]> {
    assert!(data.len().is_multiple_of(32));
    data.as_chunks::<32>()
        .0
        .iter()
        .map(|r| {
            std::array::from_fn(|i| u64::from_le_bytes(r[i * 8..i * 8 + 8].try_into().unwrap()))
        })
        .collect()
}

pub(super) fn run(c: &mut Channel, z: &str, d: &str) -> Value {
    let dir = Path::new(d);
    let schema = file("perf/protocol.json");
    let method = &schema["method"];
    assert_eq!(method["rounds"], 5);
    let mut evidence = vec![];
    let mut stamps = vec![];
    for (k, n) in run_all(&method["n"]).into_iter().enumerate() {
        let seed = method["holdout_seed"].as_u64().unwrap();
        let measure = |kind: &str, backend: u64, salt: u64, dump: u64, image: bool| {
            let mut cmd = Command::new(format!("target/zyme-{kind}"));
            cmd.args([k as u64, backend, n, salt, dump].map(|x| x.to_string()));
            if image {
                cmd.arg(dir.join("image"));
            }
            let out = cmd.output().unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            out.stdout
        };
        let src = method["streams"][k].as_u64().unwrap();
        let spec = file(&format!("streams/{src}.json"));
        let train = events(&measure(
            "time",
            0,
            method["training_seed"].as_u64().unwrap(),
            2,
            false,
        ));
        let tuned = c.call(&json!([42, spec, train, 0]));
        let trace = &tuned[4];
        let winner = tuned[3].as_u64().unwrap();
        assert_eq!(tuned[0], 42);
        assert_eq!(trace[0], 0);
        assert_eq!(trace[1], n * 3 / 4);
        assert_eq!(trace[4], json!([]));
        let best = trace[3]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| {
                let (id, mem, ns) = (
                    r[0].as_u64().unwrap(),
                    r[1].as_u64().unwrap(),
                    r[3].as_u64().unwrap(),
                );
                let mut ts = run_all(&r[2]);
                ts.sort_unstable();
                assert!(ts.len() == 5 && ns == ts[2] && ts[0] > 0 && mem > 0);
                (u128::from(mem) * u128::from(ns), ns, mem, id)
            })
            .min()
            .unwrap();
        assert_eq!(winner, best.3);
        let plan = json!([tuned[1], tuned[2], winner]);
        let image = c.call(&json!([50, spec, winner]));
        assert!(image[0] == 50 && image[1] == plan[0] && image[2] == winner);
        let bytes: Vec<u8> = serde_json::from_value(image[3].clone()).unwrap();
        fs::write(dir.join("image"), bytes).unwrap();
        let raw = measure("time", 0, seed, 2, false);
        let original = measure("time", 0, seed, 1, false);
        assert_eq!(raw.len() as u64, n * 32);
        let stamp = digest(&raw);
        assert_eq!(stamp, schema["native_inputs"][k]);
        stamps.push(stamp);
        assert!(original == measure("time", winner + 1, seed, 1, false));
        assert!(original == measure("time", winner + 1, seed, 1, true));
        verify(c, z, dir, &plan, &raw, &original);
        let sample = |i: usize, kind| -> Sample {
            serde_json::from_slice(&measure(
                kind,
                if i == 0 { 0 } else { winner + 1 },
                seed,
                0,
                i == 2,
            ))
            .unwrap()
        };
        let mut samples: [Vec<Sample>; 3] = std::array::from_fn(|_| Vec::new());
        for j in 0..5 {
            for i in [j % 3, (j + 1) % 3, (j + 2) % 3] {
                samples[i].push(sample(i, "time"));
            }
        }
        let heaps = [0, 1, 2].map(|i| sample(i, "meter"));
        let pin = &schema["native_witness"][k];
        assert_eq!(digest(&original), pin[0]);
        assert_eq!(trace[2], pin[1]);
        assert!(
            samples
                .iter()
                .flatten()
                .chain(&heaps)
                .all(|v| pin[2] == v[3])
        );
        let pairs = [
            samples.each_ref().map(|s| median(s, |r| r[0])),
            samples.each_ref().map(|s| median(s, |r| r[0] + r[4])),
            heaps.map(|v| v[1]),
            heaps.map(|v| v[5]),
            samples.each_ref().map(|s| median(s, |r| r[2])),
        ];
        assert!(pairs.iter().flatten().all(|v| *v > 0));
        let ratios = [1, 2].map(|j| {
            pairs.map(|p| json!([p[0], p[j], p[0] as f64 / p[j] as f64, p[0] / p[j] >= 1000]))
        });
        evidence.push(json!([
            k, n, seed, pin[0], plan, trace, ratios, samples, heaps, image[3]
        ]));
    }
    assert_eq!(evidence.len(), 6);
    json!([6, evidence, stamps])
}
