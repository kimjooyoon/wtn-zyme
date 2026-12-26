use super::{Channel, Command, Instant, Value, Write, fs, host, json, measured, sha};

fn fixture(id: usize) -> String {
    let n = match id {
        0 => 8,
        1..=3 => 1024,
        4..=5 => 1025,
        _ => unreachable!(),
    };
    let hash = sha(b"x");
    let mut s = format!("deposit p 1000000\noffer s p 10 sha256-{hash}\nprove s m 78\n");
    for (name, gross) in [
        ("a123456789012", if id == 2 { 40 } else { 100 }),
        ("b", 80),
        ("c", 80),
    ] {
        writeln!(s, "offer {name} p {gross} sha256-{hash}").unwrap();
    }
    let other = match id {
        2 => 30,
        3 | 5 => 300,
        _ => 70,
    };
    for j in 3..n {
        writeln!(s, "offer x{j} p {other} sha256-{hash}").unwrap();
    }
    s
}

struct Pair {
    z: Channel,
    w: Channel,
    counts: [usize; 6],
    trace: Option<Pages>,
    done: bool,
}

impl Pair {
    fn task(&mut self, args: Value) -> Value {
        let (mut out, cost) = self
            .z
            .measured(&json!([52,{"call":"task","args":args,"tokens":2048,"remaining":65536}]));
        self.counts[3] += 1;
        self.counts[4] += cost;
        assert_eq!(out[0], 52);
        assert_eq!(out[1]["n"], 1, "{out}");
        assert!(out[1].get("next").is_none());
        out[1]["data"][0].take()
    }

    fn evaluate(&mut self, probe: bool) -> Value {
        let scope = json!(["m", "s", "latest"]);
        let ids = json!(["a123456789012", "b", "c"]);
        let terms = json!([40, 60, 3, 24]);
        let mut state = self.task(if probe {
            json!(["reuse", 5, scope, ids, terms])
        } else {
            json!(["reuse", 0, scope, ids, []])
        });
        while state["state"] == "read" {
            assert!(self.counts[0] < 16);
            assert_eq!(state["next"]["name"], "match_paid");
            let args = &state["next"]["arguments"];
            assert_eq!(
                args.get("min_earned").map(|x| x.as_u64().unwrap()),
                probe.then_some(41)
            );
            let (body, bytes) = measured(&mut self.w, "match_paid", args);
            let items = body["items"].as_array().unwrap();
            self.counts[0] += 1;
            self.counts[1] += body["scanned"].as_u64().unwrap() as usize;
            self.counts[2] += items.len();
            self.counts[5] += bytes;
            self.done = body["next_cursor"].is_null();
            if let Some(t) = &mut self.trace {
                t.push(
                    items
                        .iter()
                        .map(|x| {
                            (
                                x["id"].as_str().unwrap().to_owned(),
                                x["earned"].as_u64().unwrap(),
                            )
                        })
                        .collect(),
                );
            }
            state = self.task(json!([
                "reuse",
                if probe { 6 } else { 1 },
                state["link"],
                [args, body]
            ]));
        }
        if state["state"] == "hold" {
            assert!(state.get("link").is_none() && state.get("next").is_none());
            return state;
        }
        let link = state["link"].take();
        if !probe {
            assert_eq!(state["state"], "ready");
            state = self.task(json!(["reuse", 2, link, terms]));
        }
        assert_eq!(state["state"], "prepare", "{state}");
        assert_eq!(state["pick"], json!([6, 72, 24]));
        let args = &state["next"]["arguments"];
        assert_eq!(state["next"]["name"], "reuse_exact");
        let (view, bytes) = measured(&mut self.w, "reuse_exact", args);
        self.counts[5] += bytes;
        let review = self.task(if probe {
            json!(["reuse", 6, link, [args, view]])
        } else {
            json!(["reuse", 3, link, terms, view])
        });
        assert_eq!(review["state"], "review");
        for k in ["grant", "retry", "dispatch"] {
            assert_eq!(review[k], false)
        }
        assert!(review.get("next").is_none());
        json!([state["pick"], state["next"], view, review])
    }
}

type Pages = Vec<Vec<(String, u64)>>;

struct Trial {
    result: Value,
    counts: [usize; 6],
    trace: Pages,
    done: bool,
    cost: [u64; 3],
}

fn trial(ledger: &str, probe: bool, kind: u8) -> Trial {
    let stage = host::Stage::new();
    let root = stage.dir("ledger");
    fs::write(root.join("market.deals"), ledger).unwrap();
    fs::write(root.join("market.needs"), []).unwrap();
    let meters = [root.join("z.rss"), root.join("w.rss")];
    let mut z = host::zyme();
    z.arg("0");
    let mut w = host::maker(&root);
    if kind == 2 {
        z = host::meter_command(&z, &meters[0]);
        w = host::meter_command(&w, &meters[1]);
    }
    let t = Instant::now();
    let mut pair = Pair {
        z: Channel::new(&mut z),
        w: Channel::new(&mut w),
        counts: [0; 6],
        trace: (kind == 0).then(Vec::new),
        done: false,
    };
    let result = pair.evaluate(probe);
    pair.z.finish();
    pair.w.finish();
    let mut cost = [t.elapsed().as_nanos().try_into().unwrap(), 0, 0];
    if kind == 2 {
        cost[1..].copy_from_slice(&meters.map(|m| host::peak(&m)));
    }
    assert_eq!(host::history(&root), ledger.as_bytes());
    assert!(fs::read(root.join("market.needs")).unwrap().is_empty());
    Trial {
        result,
        counts: pair.counts,
        trace: pair.trace.unwrap_or_default(),
        done: pair.done,
        cost,
    }
}

fn verify(lean: &mut Channel, full: &Trial, cut: &Trial) -> usize {
    assert_eq!(full.result, cut.result);
    let rows: Vec<_> = full.trace.iter().flatten().collect();
    let paid: Vec<_> = rows.iter().filter(|r| r.1 > 40).copied().collect();
    let mut observed = 0;
    let mut input = vec![json!([]), json!([0, 24]), json!([1, 12]), json!([2, 12])];
    let names = ["a123456789012", "b", "c"];
    for (idx, (key, amount)) in rows.iter().enumerate() {
        let n = names.iter().position(|x| x == key).unwrap_or(3 + idx);
        input.push(json!([n, amount]));
    }
    let mut request = Value::Array(input);
    for (i, page) in cut.trace.iter().enumerate() {
        let after = observed + page.len();
        assert!(page.iter().eq(paid[observed..after].iter().copied()));
        observed = after;
        request[0] = json!([
            5,
            3,
            40,
            3,
            24,
            observed,
            usize::from(i + 1 == cut.trace.len() && cut.done)
        ]);
        let r = lean.call(&request);
        if i + 1 == cut.trace.len() {
            assert_eq!(r, json!([1, 6, 72, 24]));
        } else {
            assert_eq!(r, json!([0]));
        }
    }
    cut.trace.len()
}

fn observations(ledger: &str, base: [Trial; 2]) -> Value {
    let mut series = [[[0u64; 5]; 3]; 2];
    for k in [1u8, 2] {
        for (i, first) in [0, 1, 0, 1, 0].into_iter().enumerate() {
            for slot in 0..2 {
                let lane = (first + slot + k as usize) % 2;
                let r = trial(ledger, lane == 1, k);
                assert_eq!(r.result, base[lane].result);
                assert_eq!(r.counts, base[lane].counts);
                for m in if k == 1 { 0..1 } else { 1..3 } {
                    series[lane][m][i] = r.cost[m]
                }
            }
        }
    }
    let out: [Value; 2] = std::array::from_fn(|i| {
        let sig = sha(&serde_json::to_vec(&base[i].result).unwrap());
        json!([base[i].counts, sig, series[i]])
    });
    json!(out)
}

pub(crate) fn bench(c: &mut Channel, lean: &mut Channel) -> Value {
    let mut rows = vec![];
    let mut checks = 0;
    for id in 0..4 {
        let ledger = fixture(id);
        let pair = [false, true].map(|probe| trial(&ledger, probe, 0));
        checks += verify(lean, &pair[0], &pair[1]);
        let raw = observations(&ledger, pair);
        rows.push(json!([id, sha(ledger.as_bytes()), raw]));
    }
    let covered = trial(&fixture(4), true, 0);
    assert_eq!(covered.counts[0], 1);
    assert_eq!(covered.result[0], json!([6, 72, 24]));
    let missing = trial(&fixture(5), true, 0);
    assert_eq!(missing.counts[0], 16);
    assert_eq!(missing.result["reason"], "scan_cap");
    let raw = json!([632, rows]);
    let decision = c.call(&json!([62, 12, raw]));
    assert_eq!(decision[0], 62, "{decision}");
    assert_eq!(decision[1][0], 632);
    assert_eq!(checks, 22);
    json!({"id":627,"raw":raw,"decision":decision[1],"oracle":checks,"edge":[covered.counts,missing.counts],"writes":0})
}

pub(crate) fn run(c: &mut Channel) -> Value {
    let mut lean = Channel::new(Command::new("lean").args([
        "+leanprover/lean4:v4.34.1",
        "-DwarningAsError=true",
        "-R",
        "proof/ledger",
        "--run",
        "proof/ledger/ReuseCheck.lean",
    ]));
    let v = bench(c, &mut lean);
    lean.finish();
    v
}
