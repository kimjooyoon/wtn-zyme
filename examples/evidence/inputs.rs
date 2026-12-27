use super::{
    Channel,
    delivery::{cmd, send},
    host,
    judge::sha,
    supply::stats,
};
use serde_json::{Value, json};
use std::{env, fs, path::Path, time::Instant};

pub(super) fn fixture(mode: usize) -> (String, String, String, Value, Value) {
    let required = format!("sha256-{}", sha(b"x"));
    let catalog = format!(
        "product part by cat gives {required} cost=10\nproduct use by bob takes {required} gives summary cost=10\nneed n by ann wants summary cost<=30\n"
    );
    let mut data = String::from(
        "deposit ann 100\ndeposit cat 100\ndeposit bob 100\njudge judy\noffer n.part ann 10 cat",
    );
    let mut offset = Value::Null;
    let mut proof = Value::Null;
    match mode {
        0 | 3 => {
            data.push_str(&format!(" {required}\n"));
            if mode == 0 {
                offset = json!(data.len());
                proof = json!(required);
                data.push_str("prove n.part cat 78\n");
            }
        }
        _ => {
            data.push('\n');
            offset = json!(data.len());
            data.push_str(&format!(
                "claim n.part cat {}\naccept n.part ann\n",
                if mode == 1 { "78" } else { "79" }
            ));
        }
    }
    (catalog, data, required, offset, proof)
}

fn gate(c: &mut Channel, exe: &Path, mode: usize) -> Value {
    let stage = host::Stage::new();
    let root = stage.dir("gate");
    let (catalog, data, required, offset, proof) = fixture(mode);
    fs::write(root.join("market.needs"), &catalog).unwrap();
    fs::write(root.join("market.deals"), &data).unwrap();
    let rev = sha(&host::line(&json!([catalog, data, "ann"])));
    let mut req = json!([
        66,
        2,
        rev,
        [["n.part", offset, required, proof, mode != 3]],
        null
    ]);
    let mut trace = Vec::new();
    let mut result = c.call(&req);
    trace.push(json!([req, result]));
    if !result[4].as_array().unwrap().is_empty() {
        let read = send(true, 1, "read", json!({"id":"n.part"}));
        let raw = host::run(&mut cmd(exe, &root, "--buyer"), &read);
        let answer = host::decode(&raw);
        let text = answer["result"]["structuredContent"]["value"]
            .as_str()
            .unwrap();
        assert!(matches!(text, "x" | "y"));
        req[4] = json!([
            result[5],
            [[0, format!("sha256-{}", sha(text.as_bytes())) == required]]
        ]);
        result = c.call(&req);
        trace.push(json!([req, result]));
    }
    let args = send(true, 1, "quote", json!({"need":"n"}));
    let raw = host::run(&mut cmd(exe, &root, "--buyer"), &args);
    let answer = host::decode(&raw);
    let quote = &answer["result"];
    assert_eq!(
        result[2],
        json!([mode < 2, (mode >= 2).then_some(0), false, false])
    );
    assert_eq!(result[3], json!([mode]));
    if mode < 2 {
        assert_eq!(
            quote["structuredContent"]["offers"],
            json!(["offer n.use ann 10 bob"]),
            "{quote}"
        );
    } else {
        let why = if mode == 2 {
            "input_mismatch n.part"
        } else {
            "input_pending n.part"
        };
        assert!(
            quote["isError"] == true && quote.to_string().contains(why),
            "{quote}"
        );
    }
    assert_eq!(host::history(&root), data.as_bytes());
    assert_eq!(
        fs::read(root.join("market.needs")).unwrap(),
        catalog.as_bytes()
    );
    json!([mode, sha(&raw), trace])
}

fn batch(c: &mut Channel, exe: &Path, binary: &str, n: usize) -> Value {
    let stage = host::Stage::new();
    let root = stage.dir("batch");
    let text = "x".repeat(1024);
    let proof = format!("check-{}", sha(b"has x"));
    let want = format!("sha256-{}", sha(text.as_bytes()));
    let mut lines = format!(
        "deposit ann 10000\ndeposit cat 100\ncheck 6861732078\noffer seed ann 10 cat {proof}\n"
    );
    let at = lines.len();
    lines.push_str(&format!("prove seed cat {}\n", hex::encode(&text)));
    let ids = (0..n).map(|i| format!("p{i}")).collect::<Vec<_>>();
    for id in &ids {
        lines.push_str(&format!(
            "offer {id} ann 10 cat {proof}\nreuse {id} cat seed\n"
        ));
    }
    fs::write(root.join("market.deals"), &lines).unwrap();
    fs::write(root.join("market.needs"), "").unwrap();
    let scope = sha(&host::line(&json!(["ann", lines])));
    let mut grants = vec![0u8; n.div_ceil(8)];
    for j in 0..n {
        grants[j / 8] |= 1 << (j % 8);
    }
    let rows = json!([n, "p", at, want, proof, hex::encode(&grants)]);
    let mut frame = json!([66, 2, scope, rows, null]);
    let digest = sha(&host::line(&json!(vec![true; n])));
    let mut observe = |c: &mut Channel, i: usize, memory: bool| {
        let mut wire = 0;
        let start = Instant::now();
        let mut plan = Value::Null;
        let ask = if i == 0 {
            ids.iter().collect::<Vec<_>>()
        } else {
            frame[4] = Value::Null;
            let (reply, size) = c.measured(&frame);
            wire += size;
            plan = reply;
            plan[4]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| &ids[v.as_u64().unwrap() as usize])
                .collect()
        };
        let req = send(true, 1, "reads", json!({"ids":ask,"same_text":true}));
        let (raw, rss) = host::observe(&mut cmd(exe, &root, "--buyer"), &req, memory);
        let page = host::decode(&raw);
        let items = page["result"]["structuredContent"]["items"]
            .as_array()
            .unwrap();
        assert_eq!(items.len(), ask.len());
        let mut checked = 0;
        let mut results = Vec::new();
        for (j, v) in items.iter().enumerate() {
            let ok = if let Some(value) = v.as_str() {
                assert_eq!(value, text);
                checked += 1;
                format!("sha256-{}", sha(value.as_bytes())) == want
            } else {
                let k = v.as_u64().unwrap() as usize;
                assert!(k < j && items[k].is_string());
                results[k]
            };
            results.push(ok);
        }
        let mut final_review = Value::Null;
        if i == 1 {
            assert_eq!(plan[4], json!([0]));
            frame[4] = json!([plan[5], [[0, results[0]]]]);
            let (reply, size) = c.measured(&frame);
            wire += size;
            results = vec![reply[3] == 1; n];
            final_review = reply;
        }
        let elapsed = u64::try_from(start.elapsed().as_nanos()).unwrap();
        assert_eq!(results, vec![true; n]);
        let hash = sha(&host::line(&json!(results)));
        assert_eq!(hash, digest);
        let step = if i == 1 {
            json!([frame, plan, final_review])
        } else {
            Value::Null
        };
        let metrics = json!([ask.len(), checked, req.len(), raw.len(), wire]);
        (metrics, step, hash, elapsed, rss)
    };
    let mut time = [(); 2].map(|_| [vec![], vec![]]);
    let mut peaks = [(); 2].map(|_| [vec![], vec![]]);
    let mut bytes = [Value::Null, Value::Null];
    let mut trace = Value::Null;
    for r in 0..50 {
        for i in [r % 2, 1 - r % 2] {
            let (metrics, step, _, elapsed, rss) = observe(c, i, r % 25 >= 20);
            if i == 1 {
                if r == 0 {
                    trace = step.clone();
                }
                assert_eq!(trace, step);
            }
            if r == 0 {
                bytes[i] = metrics.clone();
            }
            assert_eq!(bytes[i], metrics);
            if r % 25 < 20 {
                time[r / 25][i].push(elapsed);
            } else {
                peaks[r / 25][i].push(rss);
            }
        }
    }
    let observations = json!([time, peaks]);
    let ns = time.map(|pair| pair.map(stats));
    let peak = peaks.map(|pair| pair.map(stats));
    let samples = [0, 1].map(|pass| {
        [0, 1].map(|i| {
            let total = (2..5).map(|j| bytes[i][j].as_u64().unwrap()).sum::<u64>();
            json!([ns[pass][i][0], ns[pass][i][1], peak[pass][i][2], total])
        })
    });
    let route = json!([67, 2, [binary, scope, digest, n], samples]);
    let choice = c.call(&route);
    let index = choice[2].as_u64().unwrap() as usize;
    assert!(index <= 1);
    let (actual, step, seen, elapsed, _) = observe(c, index, false);
    assert_eq!(actual, bytes[index]);
    assert_eq!(&step, if index == 1 { &trace } else { &Value::Null });
    assert_eq!(host::history(&root), lines.as_bytes());
    assert!(fs::read(root.join("market.needs")).unwrap().is_empty());
    let mut prep = trace[0].clone();
    prep[4] = Value::Null;
    let input = [host::line(&prep), host::line(&trace[0])].concat();
    let cold = (0..5)
        .map(|_| {
            let (result, rss) = host::observe(host::zyme().arg("0"), &input, true);
            assert_eq!(host::lines(&result), trace.as_array().unwrap()[1..]);
            rss
        })
        .collect::<Vec<_>>();
    json!({"n":n,"same":digest,"wire":bytes,"ns":ns,"wtn_rss_B":peak,"trace":trace,"decision":[route,choice],
        "raw":observations,"cold":cold,"applied":[index,seen,actual,elapsed],"cold_zyme_rss_B":stats(cold.clone())})
}

pub(super) fn run(c: &mut Channel) -> Value {
    let exe = Path::new(&env::var("WTN_NEW").unwrap())
        .canonicalize()
        .unwrap();
    let gate = (0..4).map(|i| gate(c, &exe, i)).collect::<Vec<_>>();
    let binary = sha(&fs::read(&exe).unwrap());
    let rows = [1, 64, 256].map(|n| batch(c, &exe, &binary, n));
    json!({"v":1,"graph":[643,644,647,649],"binary":binary,"gate":gate,"rows":rows,
        "paths":["wtn.same_text","zyme.plan+wtn.same_text+zyme.review"],
        "scope":"known_authorized_origins_warm_zyme_cold_wtn_to_bool_vector",
        "wire":["orders","body_hashes","wtn_in_B","wtn_out_B","zyme_in_out_B"],
        "samples":[20,5],"units":["p50","p95","max"],"retry":false,"dispatch":false})
}
