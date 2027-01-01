use super::{Channel, host, judge::sha};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{BufRead, Write},
    process::Command,
    time::Instant,
};

fn call(id: usize, args: Value) -> Vec<u8> {
    host::line(
        &json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":"zyme","arguments":args}}),
    )
}

fn get(r: usize, from: usize, take: usize, tokens: usize) -> Vec<u8> {
    call(
        4,
        json!({"get":r,"from":from,"take":take,"tokens":tokens,"remaining":10000,"reserve":500}),
    )
}

fn read(c: &mut Channel, q: &[u8], line: &mut Vec<u8>) {
    c.input.write_all(q).unwrap();
    line.clear();
    assert_ne!(c.output.read_until(b'\n', line).unwrap(), 0);
}

fn sample(c: &mut Channel, q: &[u8], expected: &[u8]) -> u64 {
    let mut line = Vec::with_capacity(expected.len());
    let start = Instant::now();
    for _ in 0..12 {
        read(c, q, &mut line);
        assert_eq!(line, expected);
    }
    (start.elapsed().as_nanos() / 12) as u64
}

struct Grid {
    channels: Vec<Channel>,
    digest: Sha256,
    charged: usize,
}

impl Grid {
    fn check(&mut self, q: &[u8]) -> (Value, Vec<u8>) {
        let mut expected = Vec::new();
        read(&mut self.channels[0], q, &mut expected);
        for c in &mut self.channels[1..] {
            let mut actual = Vec::new();
            read(c, q, &mut actual);
            assert_eq!(actual, expected);
        }
        self.digest.update(&expected);
        let reply = host::decode(&expected);
        let result = &reply["result"];
        assert!(result.is_object());
        let value = if let Some(text) = result["content"][0]["text"].as_str() {
            let mut v: Value = serde_json::from_str(text).unwrap();
            let left = v["left"].as_u64().unwrap();
            v["left"] = 10000.into();
            assert_eq!(
                10000 - left,
                serde_json::to_vec(&v.to_string()).unwrap().len() as u64 + 5
            );
            self.charged += 1;
            v
        } else {
            assert_eq!(result["isError"], true);
            assert_eq!(result["content"], json!([]));
            Value::Null
        };
        (value, expected)
    }

    fn pair(&mut self, r: usize, from: usize, take: usize, tokens: usize) -> Value {
        let q = get(r, from, take, tokens);
        let (v, expected) = self.check(&q);
        assert!(v.get("fault").is_none() && v.is_object());
        let mut times = [Vec::new(), Vec::new()];
        for block in 0..36 {
            for i in [0, 1, 1, 0] {
                let ns = sample(&mut self.channels[i], &q, &expected);
                if block >= 5 {
                    times[i].push(ns);
                }
            }
        }
        let p = times.map(|mut a| {
            a.sort_unstable();
            [a[31], a[58]]
        });
        json!([
            [r, from, take, tokens],
            v["data"].as_array().map(Vec::len).unwrap_or(0),
            expected.len(),
            p
        ])
    }
}

pub fn run(paths: &[String]) -> Value {
    assert!(matches!(paths.len(), 1 | 2));
    let stage = host::Stage::new();
    let mut grid = Grid {
        channels: Vec::new(),
        digest: Sha256::new(),
        charged: 0,
    };
    let mut binary = Vec::new();
    for (i, path) in paths.iter().enumerate() {
        let exe = fs::canonicalize(path).unwrap();
        binary.push(sha(&fs::read(&exe).unwrap()));
        let mut c = Channel::new(
            Command::new(exe)
                .args(["17", "0"])
                .env_clear()
                .current_dir(stage.dir(&i.to_string())),
        );
        let v=c.call(&json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}));
        assert_eq!(v["result"]["protocolVersion"], "2025-11-25");
        c.input
            .write_all(&host::line(
                &json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            ))
            .unwrap();
        grid.channels.push(c);
    }
    let mut sizes = vec![];
    for (i, (name, args)) in [
        ("find", json!(["list", "*"])),
        (
            "price_step",
            Value::Array((0..4096).map(|i| json!([i, 0, 1, i % 2])).collect()),
        ),
        (
            "ledger",
            Value::Array((0..1024).map(|i| json!(["deposit", i % 9, 0, 1])).collect()),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let (v, _) = grid.check(&call(
            i + 1,
            json!({"call":name,"args":args,"remaining":10000,"reserve":500,"take":0}),
        ));
        assert_eq!(v["ref"], i + 1);
        sizes.push(v["n"].as_u64().unwrap() as usize);
    }
    assert!(sizes[0] > 100 && sizes[1..] == [4096, 1024]);
    let mut cases = 0;
    let mut empty = 0;
    for (i, &n) in sizes.iter().enumerate() {
        for s in [
            0,
            1,
            8,
            9,
            10,
            62,
            63,
            64,
            98,
            99,
            100,
            n - 64,
            n - 2,
            n - 1,
            n,
            n + 1,
        ] {
            for k in [0, 1, 2, 12, 64] {
                for t in [
                    0, 100, 111, 112, 113, 120, 124, 127, 128, 129, 140, 165, 184, 224, 255, 256,
                    320, 383, 384, 385, 512, 768, 1024, 2048, 4096, 4097,
                ] {
                    let (v, _) = grid.check(&get(i + 1, s, k, t));
                    if v.is_null() {
                        assert!(t < 112);
                        empty += 1;
                    } else if t < 112 {
                        assert_eq!(v["need"], 112);
                    } else if s > 4096 {
                        assert_eq!(v["fault"], "shape");
                    } else if s > n {
                        assert_eq!(v["fault"], "arity");
                    } else if v["ref"].is_null() {
                        assert!(v["next"]["tokens"].as_u64().unwrap() > t as u64);
                        assert_eq!(v["next"]["from"], s);
                    } else {
                        assert_eq!(v["ref"], i + 1);
                        assert_eq!(v["n"], n);
                        if k > 0 {
                            let count = v["data"].as_array().unwrap().len();
                            assert!(count <= k && s + count <= n && (count > 0 || s == n));
                            if s + count < n {
                                assert_eq!(v["next"], json!({"from":s+count,"get":i+1}));
                            } else {
                                assert!(v.get("next").is_none());
                            }
                        }
                    }
                    cases += 1;
                }
            }
        }
    }
    let mut out = json!({"v":1,"scope":"synthetic","graph":[5,52,561,562],"sizes":sizes,"binary":binary,
        "cases":cases,"charged":grid.charged-3,"empty":empty,"digest":hex::encode(grid.digest.clone().finalize())});
    if paths.len() == 2 {
        let mut pairs = vec![];
        for (i, &n) in sizes.iter().enumerate() {
            for (start, take, cap) in [
                (0, 64, 4096),
                (0, 12, 384),
                (0, 0, 112),
                (n - 1, 64, 4096),
                (n, 64, 112),
            ] {
                pairs.push(grid.pair(i + 1, start, take, cap));
            }
        }
        out["pair"] = json!({"clock":"warm_stdio_ns","quantile":[50,95],"order":[0,1,1,0],"warmup":5,
            "blocks":31,"calls":12,"rows":pairs});
    }
    for c in grid.channels {
        c.finish();
    }
    out
}
