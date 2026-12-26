use super::{Agent, Channel, Value, choice, fs, host, json, preview, read, sha};
use std::fmt::Write;

pub(super) struct Session {
    a: Agent,
    link: Value,
    pub(super) policies: usize,
}

fn call(a: &mut Agent, args: Value) -> Value {
    let q = json!({"call":"task","args":args,"remaining":65536,"tokens":4096,"take":64});
    let mut page = a.tool(&q);
    assert!(page.get("fault").is_none() && page.get("next").is_none());
    assert_eq!(page["n"], 1);
    page["data"][0].take()
}

fn sweep(a: &mut Agent, args: Value) -> Vec<Value> {
    let mut q = json!({"call":"task","args":args});
    let mut rows = vec![];
    loop {
        q["remaining"] = 65536.into();
        q["tokens"] = 4096.into();
        q["take"] = 64.into();
        let mut v = a.tool(&q);
        assert!(v.get("fault").is_none());
        let old = rows.len();
        rows.append(v["data"].as_array_mut().unwrap());
        assert!(rows.len() > old && rows.len() <= 4096);
        if v.get("next").is_none() {
            assert_eq!(v["n"], rows.len());
            return rows;
        }
        q = v["next"].take();
        assert_eq!(q["from"], rows.len());
    }
}

impl Session {
    pub(super) fn new() -> Self {
        Self {
            a: Agent::open(None).unwrap(),
            link: Value::Null,
            policies: 0,
        }
    }
    pub(super) fn compile(&mut self, f: &Value) {
        let mut r = call(&mut self.a, json!(["reuse", 0, f[0], f[1], f[3]]));
        assert_eq!(r["state"], "ready");
        assert_eq!(r["revision"], f[3][0][1]["revision"]);
        self.link = r["link"].take();
    }
    pub(super) fn plan(&mut self, terms: &Value) -> Value {
        call(&mut self.a, json!(["reuse", 2, self.link, terms]))
    }
    pub(super) fn review(&mut self, terms: &Value, v: &Value) -> Value {
        call(&mut self.a, json!(["reuse", 3, self.link, terms, v]))
    }
    fn product(&mut self, p: &Value) -> Vec<Value> {
        sweep(&mut self.a, json!(["reuse", 4, self.link, p]))
    }
    pub(super) fn grid(&mut self, f: &Value, lean: &mut Channel) {
        let ids = f[1].as_array().unwrap();
        let mut model = vec![json!([4, ids.len(), 1])];
        for id in ids {
            let item = f[3]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|p| p[1]["items"].as_array().unwrap())
                .find(|v| v["id"] == *id)
                .unwrap();
            model.push(json!([
                item["earned"],
                format!("reuse {} m s\n", id.as_str().unwrap()).len()
            ]));
        }
        let first = model[1][0].as_u64().unwrap();
        let units = [0, 2, first - 1, first, first + 1, 256_000_000_000];
        let mins = [0u64, 100, 32_768_000_000_000];
        let limits = [1, 2, 4, 8];
        let caps = [12, 24, 36, 48, 64, 96];
        let matrix = json!(["product", units, mins, limits, caps]);
        let rows = self.product(&matrix);
        for u in units {
            for m in mins {
                for k in limits {
                    for b in caps {
                        model.push(json!([u, m, k, b]));
                    }
                }
            }
        }
        assert_eq!(rows.len(), 432);
        let explicit = json!(&model[ids.len() + 1..]);
        assert_eq!(self.product(&explicit), rows);
        let oracle = lean.call(&Value::Array(model));
        assert_eq!(oracle.as_array().unwrap().len(), rows.len());
        for (idx, row) in rows.iter().enumerate() {
            assert_eq!(&oracle[idx], row, "{idx}")
        }
        self.policies += rows.len();
    }
}

fn policy_list() -> Vec<Value> {
    let mut v = vec![];
    for k in [1, 2, 4, 8] {
        for b in [12, 24, 36, 48, 64, 96] {
            v.push(json!([2, 100, k, b]))
        }
    }
    v
}

fn send(args: Value) -> Vec<u8> {
    host::line(&json!([52,{"call":"task","args":args,"remaining":65536,"tokens":4096,"take":64}]))
}

fn answers(bytes: &[u8], mode: usize, link: &Value) -> Vec<Value> {
    let mut frames = host::lines(bytes);
    assert_eq!(frames.len(), [24, 25, 2][mode]);
    let mut rows = vec![];
    for (i, frame) in frames.iter_mut().enumerate() {
        assert_eq!(frame[0], 52);
        let r = &mut frame[1];
        assert!(r.get("fault").is_none() && r.get("next").is_none());
        let data = r["data"].as_array_mut().unwrap();
        if i == 0 && mode != 0 {
            assert_eq!(data.len(), 1);
            assert_eq!(data[0]["state"], "ready");
            assert_eq!(&data[0]["link"], link);
        } else {
            assert_eq!(data.len(), if mode == 2 { 24 } else { 1 });
            rows.append(data);
        }
    }
    assert_eq!(rows.len(), 24);
    rows
}

fn series(f: &Value) -> Value {
    let open = json!(["reuse", 0, f[0], f[1], f[3]]);
    let link = json!([1, sha(&serde_json::to_vec(&open).unwrap())]);
    let bind = send(open);
    let mut requests = [vec![], bind.clone(), bind];
    for terms in policy_list() {
        let mut frame = f.clone();
        frame[2] = terms.clone();
        requests[0].extend(send(json!(["run", "fit_reuse", frame])));
        requests[1].extend(send(json!(["reuse", 2, link, terms])));
    }
    requests[2].extend(send(json!([
        "reuse",
        4,
        link,
        [
            "product",
            [2],
            [100],
            [1, 2, 4, 8],
            [12, 24, 36, 48, 64, 96]
        ]
    ])));
    let mut ns = [[0; 5]; 3];
    let mut rss = [[0; 5]; 3];
    let mut outcomes: [Vec<u8>; 3] = std::array::from_fn(|_| vec![]);
    for round in 0..5 {
        for memory in [false, true] {
            for i in 0..3 {
                let mode = (round + i) % 3;
                let (out, measurement) =
                    host::observe(host::zyme().arg("0"), &requests[mode], memory);
                if memory {
                    rss[mode][round] = measurement
                } else {
                    ns[mode][round] = measurement
                }
                if outcomes[mode].is_empty() {
                    outcomes[mode] = out;
                } else {
                    host::check_bytes(&outcomes[mode], &out)
                }
            }
        }
    }
    let results: [Vec<Value>; 3] = std::array::from_fn(|i| answers(&outcomes[i], i, &link));
    assert_eq!(results[0], results[1]);
    for (plan, summary) in results[0].iter().zip(&results[2]) {
        assert_eq!(choice(plan), json!([summary[0], summary[1], summary[2]]));
        let code = if plan["state"] == "prepare" {
            2
        } else if plan["reason"] == "min_margin" {
            1
        } else {
            0
        };
        assert_eq!(summary[3], code);
    }
    let samples: [Value; 3] = std::array::from_fn(|i| {
        json!([
            requests[i].len(),
            outcomes[i].len(),
            ns[i],
            rss[i],
            sha(&serde_json::to_vec(&results[i]).unwrap())
        ])
    });
    let raw = json!([624, [133, 3, 24], samples]);
    let mut z = Channel::new(host::zyme().arg("0"));
    let decision = z.call(&json!([62, 11, raw]));
    z.finish();
    assert_eq!(decision[0], 62);
    assert_eq!(decision[1][0], 624);
    json!({"order":["full","index_with_compile","summary_with_compile"],"raw":raw,"decision":decision[1]})
}

pub(super) fn outsiders(lean: &mut Channel) -> Value {
    let stage = host::Stage::new();
    let root = stage.dir("ledger");
    let hash = sha(b"x");
    let mut ledger = format!(
        "deposit p 50000\noffer s p 10 sha256-{hash}\nprove s m 78\noffer a123456789012 p 100 sha256-{hash}\n"
    );
    for i in 0..130 {
        writeln!(ledger, "offer x{i} p 300 sha256-{hash}").unwrap();
    }
    writeln!(
        ledger,
        "offer b p 80 sha256-{hash}\noffer c p 80 sha256-{hash}"
    )
    .unwrap();
    fs::write(root.join("market.deals"), &ledger).unwrap();
    fs::write(root.join("market.needs"), []).unwrap();
    let mut w = Channel::new(&mut host::maker(&root));
    let mut s = Session::new();
    let mut f = json!([
        ["m", "s", "latest"],
        ["a123456789012", "b", "c"],
        [2, 100, 3, 24],
        []
    ]);
    let mut step = call(&mut s.a, json!(["reuse", 0, f[0], f[1], []]));
    for count in [64, 64, 5] {
        assert_eq!(step["state"], "read");
        assert_eq!(step["next"]["name"], "match_paid");
        let args = &step["next"]["arguments"];
        let body = read(&mut w, "match_paid", args);
        assert_eq!(body["items"].as_array().unwrap().len(), count);
        let page = json!([args, body]);
        f[3].as_array_mut().unwrap().push(page.clone());
        step = call(&mut s.a, json!(["reuse", 1, step["link"], page]));
    }
    assert_eq!(step["state"], "ready");
    s.link = step["link"].take();
    s.grid(&f, lean);
    let plan = s.plan(&f[2]);
    assert_eq!(plan["pick"], json!([6, 148, 24]));
    let args = &plan["next"]["arguments"];
    assert_eq!(args, &preview(&f, &json!(["b", "c"])));
    let v = read(&mut w, "reuse_exact", args);
    assert_eq!(s.review(&f[2], &v)["state"], "review");
    w.finish();
    assert_eq!(host::history(&root), ledger.as_bytes());
    assert!(fs::read(root.join("market.needs")).unwrap().is_empty());
    json!({"pages":[64,64,5],"outside":130,"pick":plan["pick"],"policies":s.policies,"series":series(&f)})
}
