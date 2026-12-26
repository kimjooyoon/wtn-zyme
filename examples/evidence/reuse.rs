mod index;
pub(super) mod probe;
use super::{Channel, file, host, judge::sha};
use serde_json::{Value, json};
use std::{cmp::Reverse, fmt::Write, fs, process::Command, time::Instant};
use wtn_zyme::Agent;

fn read(w: &mut Channel, name: &str, args: &Value) -> Value {
    measured(w, name, args).0
}

fn measured(w: &mut Channel, name: &str, args: &Value) -> (Value, usize) {
    match name {
        "match_paid" => assert_eq!(args["source"], "s"),
        "reuse_exact" => {
            assert_eq!(args["prepare"], true);
            assert_eq!(args.as_object().unwrap().len(), 7);
            assert!(!args["candidates"].as_array().unwrap().is_empty());
            assert!(args.get("commit_revision").is_none());
        }
        _ => unreachable!(),
    }
    let (mut frame,bytes) = w.measured(&json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{
        "_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28",
            "io.modelcontextprotocol/clientCapabilities":{},"io.github.kimjooyoon/structuredOnly":true},
        "name":name,"arguments":args}}));
    assert!(frame.get("error").is_none() && frame["result"]["isError"] != true);
    let mut v = frame["result"]["structuredContent"].take();
    if name == "reuse_exact" {
        let ticket = v.as_object_mut().unwrap().remove("ticket").is_some();
        assert_eq!(v["status"], "preview");
        assert_eq!(v["revision"], args["if_revision"]);
        assert_eq!(v["eligible"], ticket);
    }
    (v, bytes)
}

fn task(a: &mut Agent, name: &str, input: &Value) -> Value {
    let mut r =
        a.tool(&json!({"call":"task","args":["run",name,input],"tokens":2048,"remaining":65536}));
    assert!(r.get("fault").is_none() && r.get("next").is_none());
    r["data"][0].take()
}

fn rows(f: &Value) -> Vec<[u64; 2]> {
    let items = f[3][0][1]["items"].as_array().unwrap();
    f[1].as_array()
        .unwrap()
        .iter()
        .map(|id| {
            let item = items.iter().find(|r| r["id"] == *id).unwrap();
            let earned = item["earned"].as_u64().unwrap();
            let bytes = format!("reuse {} m s\n", id.as_str().unwrap()).len();
            [earned.saturating_sub(2), bytes as u64]
        })
        .collect()
}

fn enumerate(f: &Value, k: u64, b: u64) -> [u64; 3] {
    let rows = rows(f);
    let mut winner = (0, Reverse(0), Reverse(0));
    for mask in 0u64..(1 << rows.len()) {
        if u64::from(mask.count_ones()) > k {
            continue;
        }
        let (mut gain, mut size) = (0, 0);
        for (at, [v, w]) in rows.iter().enumerate() {
            if mask & (1 << at) != 0 {
                gain += v;
                size += w;
            }
        }
        if size <= b {
            winner = winner.max((gain, Reverse(size), Reverse(mask)));
        }
    }
    let (margin, Reverse(bytes), Reverse(mask)) = winner;
    [mask, margin, bytes]
}

fn choice(plan: &Value) -> Value {
    match plan["state"].as_str().unwrap() {
        "prepare" => plan["pick"].clone(),
        "hold" => {
            assert!(plan.get("next").is_none());
            match plan["reason"].as_str().unwrap() {
                "no_fit" => json!([0, 0, 0]),
                "min_margin" => plan["pick"].clone(),
                _ => unreachable!(),
            }
        }
        _ => unreachable!(),
    }
}

fn selected(ids: &Value, mask: u64) -> Value {
    Value::Array(
        ids.as_array()
            .unwrap()
            .iter()
            .enumerate()
            .filter(|(i, _)| mask & (1 << i) != 0)
            .map(|(_, id)| id.clone())
            .collect(),
    )
}

fn preview(f: &Value, ids: &Value) -> Value {
    json!({"candidates":ids,"prepare":true,"if_revision":f[3][0][1]["revision"],
        "unit_cost":2,"min_margin":100,"limit":f[2][2],"max_event_bytes":f[2][3]})
}

#[derive(Default)]
struct Counts {
    cases: usize,
    improved: usize,
    prior: usize,
    passed: usize,
    previews: usize,
}

#[derive(Default)]
struct Timing {
    exhaustive: Vec<u128>,
    fit: Vec<u128>,
    prefix: Vec<u128>,
    review: Vec<u128>,
    compile: Vec<u128>,
    indexed: Vec<u128>,
    cached_review: Vec<u128>,
}

fn timed<T>(samples: &mut Vec<u128>, action: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let value = action();
    samples.push(start.elapsed().as_nanos());
    value
}

fn stats(v: &mut [u128]) -> Value {
    v.sort_unstable();
    json!([v.len(), v[v.len() / 2], v[(v.len() * 95).div_ceil(100) - 1]])
}

struct Trial {
    a: Agent,
    lean: Channel,
    times: Timing,
    compiled: index::Session,
}

impl Trial {
    fn compare(&mut self, w: &mut Channel, f: &Value, h: &mut Counts) -> [u64; 4] {
        let k = f[2][2].as_u64().unwrap();
        let b = f[2][3].as_u64().unwrap();
        let mut input = vec![[k, b]];
        input.extend(rows(f));
        let oracle = self.lean.call(&json!(input));
        let [mask, gain, bytes]: [u64; 3] = serde_json::from_value(oracle.clone()).unwrap();
        let eligible = gain >= 100;
        let base = timed(&mut self.times.prefix, || {
            read(w, "reuse_exact", &preview(f, &f[1]))
        });
        let margin = base["margin"].as_u64().unwrap();
        assert!(margin <= gain);
        assert_eq!(base["eligible"], margin >= 100);
        h.cases += 1;
        h.improved += usize::from(gain > margin);
        h.prior += usize::from(margin >= 100);
        h.passed += usize::from(eligible);
        let expected = preview(f, &selected(&f[1], mask));
        let mut control = Value::Null;
        let mut indexed = Value::Null;
        let mut fit = Value::Null;
        for rank in 0..3 {
            let mode = (rank + h.cases) % 3;
            if mode != 0 {
                let mut run = || {
                    let plan = if mode == 1 {
                        task(&mut self.a, "fit_reuse", f)
                    } else {
                        self.compiled.plan(&f[2])
                    };
                    assert_eq!(choice(&plan), oracle);
                    assert_eq!(plan["state"] == "prepare", eligible);
                    if eligible {
                        assert_eq!(plan["next"]["name"], "reuse_exact");
                        let args = &plan["next"]["arguments"];
                        assert_eq!(args, &expected);
                        let output = read(w, "reuse_exact", args);
                        if mode == 1 {
                            fit = output;
                        } else {
                            indexed = output;
                        }
                    }
                };
                if eligible {
                    timed(
                        if mode == 1 {
                            &mut self.times.fit
                        } else {
                            &mut self.times.indexed
                        },
                        run,
                    )
                } else {
                    run()
                }
            } else {
                let mut run = || {
                    let pick = enumerate(f, k, b);
                    assert_eq!(json!(pick), oracle);
                    if eligible {
                        let args = preview(f, &selected(&f[1], pick[0]));
                        assert_eq!(args, expected);
                        control = read(w, "reuse_exact", &args);
                    }
                };
                if eligible {
                    timed(&mut self.times.exhaustive, run)
                } else {
                    run()
                }
            }
        }
        assert_eq!(fit, control);
        assert_eq!(indexed, control);
        if mask != 0 {
            h.previews += 1;
            let view = if eligible {
                fit
            } else {
                read(w, "reuse_exact", &expected)
            };
            assert_eq!(view["eligible"], eligible);
            assert_eq!(view["margin"], gain);
            assert_eq!(view["event_bytes"], bytes);
            let want = expected["candidates"].as_array().unwrap();
            let got = view["ids"].as_array().unwrap();
            assert!(got.len() == want.len() && want.iter().all(|i| got.contains(i)));
            assert_eq!(view["sources"], json!(vec!["s"; want.len()]));
            if eligible {
                let mut check = f.clone();
                check.as_array_mut().unwrap().push(view);
                let r = timed(&mut self.times.review, || {
                    task(&mut self.a, "check_reuse", &check)
                });
                let v = timed(&mut self.times.cached_review, || {
                    self.compiled.review(&f[2], &check[4])
                });
                assert_eq!(v, r);
                assert_eq!(r["state"], "review");
                assert_eq!(r["mask"], mask);
                assert!(r.get("next").is_none());
                for key in ["retry", "grant", "dispatch"] {
                    assert_eq!(r[key], false)
                }
            }
        }
        [margin, gain, bytes, mask]
    }
    fn ledger(&mut self, orders: &[(String, usize)], c: Option<&mut Channel>, h: &mut Counts) {
        let stage = host::Stage::new();
        let root = stage.dir("ledger");
        let hash = sha(b"x");
        let deposit = if c.is_some() { 1000 } else { 10000 };
        let mut ledger = format!("deposit p {deposit}\noffer s p 10 sha256-{hash}\nprove s m 78\n");
        for (id, amount) in orders {
            writeln!(ledger, "offer {id} p {amount} sha256-{hash}").unwrap();
        }
        fs::write(root.join("market.deals"), &ledger).unwrap();
        fs::write(root.join("market.needs"), []).unwrap();
        let mut w = Channel::new(&mut host::maker(&root));
        let ids: Vec<_> = orders.iter().map(|(id, _)| id).collect();
        let mut f = json!([["m", "s", "latest"], ids, [2, 100, 3, 24], []]);
        let step = task(&mut self.a, "fit_reuse", &f);
        let args = &step["next"]["arguments"];
        assert_eq!(step["next"]["name"], "match_paid");
        let page = read(&mut w, "match_paid", args);
        assert_eq!(page["next_cursor"], Value::Null);
        f[3] = json!([[args, page]]);
        timed(&mut self.times.compile, || self.compiled.compile(&f));
        if let Some(c) = c {
            assert_eq!(self.compare(&mut w, &f, h), [93, 148, 24, 6]);
            let smoke = c.call(&json!([63, ["run", "fit_reuse", f]]));
            assert_eq!(smoke[1]["data"][0], task(&mut self.a, "fit_reuse", &f));
            assert_eq!(
                smoke[1]["data"][0]["next"]["arguments"]["candidates"],
                json!(["b", "c"])
            );
        } else {
            self.compiled.grid(&f, &mut self.lean);
            for k in [1, 2, 4, 8] {
                for b in [12, 24, 36, 48, 64, 96] {
                    f[2] = json!([2, 100, k, b]);
                    self.compare(&mut w, &f, h);
                }
            }
        }
        w.finish();
        assert_eq!(host::history(&root), ledger.as_bytes());
        assert!(fs::read(root.join("market.needs")).unwrap().is_empty());
    }
}

fn orders(shape: usize, seed: usize) -> Vec<(String, usize)> {
    let amount = |i: usize| 20 + (29 * seed + 17 * i) % 91;
    let highest = (0..8).map(amount).max().unwrap();
    (0..8)
        .map(|i| {
            let n = match shape {
                0 => 0,
                1 => (13 * seed + 7 * i) % 25,
                2 if amount(i) == highest => 36,
                2 => 0,
                _ => unreachable!(),
            };
            (
                format!("{}{}", (b'a' + i as u8) as char, "x".repeat(n)),
                amount(i),
            )
        })
        .collect()
}

pub(super) fn run(c: &mut Channel) -> Value {
    let lean = Channel::new(Command::new("lean").args([
        "+leanprover/lean4:v4.34.1",
        "-DwarningAsError=true",
        "-R",
        "proof/ledger",
        "--run",
        "proof/ledger/ReuseCheck.lean",
    ]));
    let mut t = Trial {
        a: Agent::open(None).unwrap(),
        lean,
        times: Timing::default(),
        compiled: index::Session::new(),
    };
    t.ledger(
        &[
            ("a123456789012".into(), 100),
            ("b".into(), 80),
            ("c".into(), 80),
        ],
        Some(c),
        &mut Counts::default(),
    );
    t.times = Timing::default();
    let mut shapes = vec![];
    let (mut cases, mut previews, mut reviews) = (0, 0, 0);
    for (shape, (improved, rescued)) in [(0, 0), (227, 63), (420, 198)].into_iter().enumerate() {
        let mut h = Counts::default();
        for seed in 0..24 {
            t.ledger(&orders(shape, seed), None, &mut h)
        }
        assert_eq!(
            (h.cases, h.improved, h.passed - h.prior),
            (576, improved, rescued)
        );
        shapes.push([h.cases, h.improved, h.prior, h.passed]);
        cases += h.cases;
        previews += h.previews;
        reviews += h.passed;
    }
    let other = index::outsiders(&mut t.lean);
    let projected = probe::bench(c, &mut t.lean);
    t.lean.finish();
    assert_eq!((cases, previews), (1728, 1664));
    let m = &mut t.times;
    assert_eq!(m.fit.len(), reviews);
    assert_eq!(m.exhaustive.len(), reviews);
    json!({"v":1,"id":610,"peer":file("ci/peers.json")[0],"fixture":[93,148,24,6],
        "ledgers":73,"cases":cases,"subsets":cases*256,"previews":previews,"reviews":reviews,
        "columns":["cases","higher_margin","prefix_eligible","fit_eligible"],"shapes":shapes,
        "writes":0,"dispatch":false,"grant":false,"retry":false,"batches":1,
        "probe":projected,"index":{"id":616,"compile":stats(&mut m.compile),"fit":stats(&mut m.indexed),
            "review":stats(&mut m.cached_review),"policies":t.compiled.policies,"outsiders":other},
        "measurement":{"unit":["n","p50_ns","p95_ns"],"paired":"eligible_same_page_select_and_wtn_prepare",
        "exhaustive":stats(&mut m.exhaustive),"fit":stats(&mut m.fit),"review":stats(&mut m.review),
        "unpaired_prefix":stats(&mut m.prefix)}})
}
