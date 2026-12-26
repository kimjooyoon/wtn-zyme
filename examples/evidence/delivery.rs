use super::{Channel, host, judge::sha};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{BufRead, Write},
    path::Path,
    process::Command,
    time::Instant,
};

fn cmd(exe: &Path, root: &Path, role: &str) -> Command {
    let mut c = Command::new("/usr/bin/env");
    c.arg("-i")
        .arg(format!("HOME={}", root.display()))
        .arg(format!("LINES_CACHE={}/cache", root.display()))
        .arg(format!("LINES_KEYS={}/keys", root.display()))
        .arg(exe)
        .arg(root)
        .args(["mcp", role, "ann", "0"]);
    c
}

fn send(modern: bool, seq: usize, name: &str, args: Value) -> Vec<u8> {
    let mut meta = json!({"io.github.kimjooyoon/structuredOnly":true});
    if modern {
        meta["io.modelcontextprotocol/protocolVersion"] = "2026-07-28".into();
        meta["io.modelcontextprotocol/clientCapabilities"] = json!({});
    }
    host::line(
        &json!({"jsonrpc":"2.0","id":seq,"method":"tools/call","params":{"name":name,"arguments":args,"_meta":meta}}),
    )
}

fn start(modern: bool) -> Vec<u8> {
    if modern {
        return Vec::new();
    }
    let mut b = host::line(
        &json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{
        "protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}),
    );
    b.extend(host::line(
        &json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
    ));
    b
}

struct Client {
    c: Channel,
    input: Vec<u8>,
    cuts: Vec<usize>,
    bytes: Vec<u8>,
    piped: bool,
    total: Vec<u64>,
    parse: Vec<u64>,
    rss: Vec<u64>,
}

impl Client {
    fn open(cmd: &mut Command, init: &[u8], wires: &[Vec<u8>], piped: bool) -> Self {
        let mut c = Channel::new(cmd);
        if !init.is_empty() {
            c.input.write_all(init).unwrap();
            let mut line = String::new();
            assert!(c.output.read_line(&mut line).unwrap() > 0);
            assert_eq!(
                host::decode(line.as_bytes())["result"]["protocolVersion"],
                "2025-11-25"
            );
        }
        let mut input = Vec::new();
        let cuts = wires
            .iter()
            .map(|r| {
                input.extend(r);
                input.len()
            })
            .collect();
        Self {
            c,
            input,
            cuts,
            piped,
            bytes: Vec::new(),
            total: vec![],
            parse: vec![],
            rss: vec![],
        }
    }
    fn round(&mut self, expected: &[String], record: bool) {
        let before = Instant::now();
        let output = &mut self.c.output;
        let input = &mut self.c.input;
        let data = &mut self.bytes;
        data.clear();
        if self.piped {
            std::thread::scope(|s| {
                let write = s.spawn(|| input.write_all(&self.input).unwrap());
                for _ in &self.cuts {
                    assert!(output.read_until(b'\n', data).unwrap() > 0);
                }
                write.join().unwrap();
            });
        } else {
            let mut from = 0;
            for &end in &self.cuts {
                input.write_all(&self.input[from..end]).unwrap();
                from = end;
                assert!(output.read_until(b'\n', data).unwrap() > 0);
            }
        }
        let parse = Instant::now();
        let rows = host::lines(data);
        assert_eq!(rows.len(), self.cuts.len());
        for (i, r) in rows.iter().enumerate() {
            assert_eq!(r["id"], i + 1);
            assert!(r.get("error").is_none());
            let result = &r["result"]["structuredContent"];
            if let Some(xs) = result["items"].as_array() {
                assert_eq!(self.cuts.len(), 1);
                assert_eq!(xs.len(), expected.len());
                assert!(result["next_index"].is_null());
                for (j, x) in xs.iter().enumerate() {
                    let literal = if let Some(k) = x.as_u64() {
                        assert!(k < j as u64);
                        &xs[k as usize]
                    } else {
                        x
                    };
                    assert_eq!(literal.as_str(), Some(expected[j].as_str()));
                }
            } else {
                assert_eq!(self.cuts.len(), expected.len());
                assert_eq!(result["value"], expected[i]);
            }
        }
        if record {
            self.total.push(before.elapsed().as_nanos() as u64);
            self.parse.push(parse.elapsed().as_nanos() as u64);
        }
    }
    fn stats(self) -> Value {
        self.c.finish();
        let summary = |mut v: Vec<u64>| {
            v.sort_unstable();
            let n = v.len();
            [v[n / 2], v[(95 * n).div_ceil(100) - 1], v[n - 1]]
        };
        let calls = self.cuts.len();
        json!({"calls":calls,"wire_B":self.input.len()+self.bytes.len()-2*calls,
            "request":sha(&self.input),"reply":sha(&self.bytes),
            "ns":summary(self.total),"parse_ns":summary(self.parse),"rss_B":summary(self.rss)})
    }
}

#[derive(Clone, Copy)]
struct Case<'a> {
    modern: bool,
    role: &'a str,
    n: usize,
    width: usize,
    repeat: bool,
}

struct Input {
    _stage: host::Stage,
    root: std::path::PathBuf,
    deals: String,
    ids: Vec<String>,
    texts: Vec<String>,
}

impl Case<'_> {
    fn input(self, prefix: char) -> Input {
        let Self {
            n, width, repeat, ..
        } = self;
        let stage = host::Stage::new();
        let root = stage.dir("market");
        let mut deals = String::from("deposit ann 10000\ndeposit bob 10000\ndeposit cy 500\n");
        let ids = (0..n)
            .map(|i| format!("{prefix}{i:03}"))
            .collect::<Vec<_>>();
        let texts = (0..n)
            .map(|i| {
                if repeat {
                    format!("{prefix}bc12345").repeat(32)
                } else if width == 7 {
                    format!("{prefix}ut-{i:03}")
                } else {
                    format!("{i:03}{prefix}{}", "abcd".repeat(63))
                }
            })
            .collect::<Vec<_>>();
        let mut texts = texts;
        if prefix == 'r' {
            for text in &mut texts {
                text.replace_range(3..4, "\"");
            }
        }
        for (id, text) in ids.iter().zip(&texts) {
            assert_eq!(text.len(), width);
            deals.push_str(&format!(
                "offer {id} ann 5 bob\nclaim {id} bob {}\naccept {id} ann\n",
                hex::encode(text)
            ));
        }
        deals.push_str("offer pending ann 5 bob\noffer foreign cy 5 bob\nclaim foreign bob 70726976617465\naccept foreign cy\n");
        fs::write(root.join("market.needs"), "").unwrap();
        fs::write(root.join("market.deals"), &deals).unwrap();
        Input {
            _stage: stage,
            root,
            deals,
            ids,
            texts,
        }
    }
}

fn trial(c: &mut Channel, exe: [&Path; 2], case: Case<'_>, prefix: char) -> Value {
    let Case {
        modern,
        role,
        n,
        width,
        repeat,
    } = case;
    let Input {
        _stage,
        root,
        deals,
        ids,
        texts,
    } = case.input(prefix);
    let init = start(modern);
    let single = ids
        .iter()
        .enumerate()
        .map(|(i, id)| send(modern, i + 1, "read", json!({"id":id})))
        .collect::<Vec<_>>();
    let mut args = json!({"ids":ids});
    if repeat {
        args["same_text"] = true.into();
    }
    let batch = vec![send(modern, 1, "reads", args)];
    let make = |i: usize| cmd(exe[i & 1], &root, role);
    let mut clients = [0, 1, 2, 3].map(|i| {
        Client::open(
            &mut make(i),
            &init,
            if i == 3 { &batch } else { &single },
            i == 2,
        )
    });
    for r in 0..36 {
        for shift in 0..4 {
            clients[(r + shift) % 4].round(&texts, r >= 5);
        }
    }
    assert_eq!(clients[0].bytes, clients[1].bytes);
    assert_eq!(clients[0].bytes, clients[2].bytes);
    let page = &host::decode(&clients[3].bytes)["result"]["structuredContent"];
    let wanted = ids
        .iter()
        .zip(&texts)
        .map(|(id, text)| json!([id, sha(text.as_bytes())]))
        .collect::<Vec<_>>();
    let verified = c.call(&json!([66, wanted, page]));
    assert_eq!(verified[1], json!([true, null, false]));
    assert_eq!(verified[2], json!(vec![0; n]));
    if n > 1 && !repeat {
        let mut alias = page.clone();
        alias["items"][1] = json!(0);
        let wrong = c.call(&json!([66, wanted, alias]));
        assert_eq!(wrong[1], json!([false, null, false]));
        assert_eq!(wrong[2][1], 2);
    }
    for r in 0..3 {
        for shift in 0..4 {
            let i = (r + shift) % 4;
            let client = &mut clients[i];
            let mut buf = init.clone();
            buf.extend(&client.input);
            let (out, rss) = host::observe(&mut make(i), &buf, true);
            assert!(out.ends_with(&client.bytes));
            client.rss.push(rss);
        }
    }
    let metrics = clients.map(Client::stats);
    assert_eq!(host::history(&root), deals.as_bytes());
    assert!(fs::read(root.join("market.needs")).unwrap().is_empty());
    let old = &metrics[0];
    let fresh = &metrics[3];
    let fits = |a: &Value, b: &Value, threshold: u128| {
        let (a, b) = (
            u128::from(a.as_u64().unwrap()),
            u128::from(b.as_u64().unwrap()),
        );
        assert!(a > 0 && b > 0);
        100 * b <= a * threshold
    };
    let accepted = n > 1
        && [&metrics[0], &metrics[1], &metrics[2]].iter().all(|m| {
            fits(&m["ns"][0], &fresh["ns"][0], 97)
                && fits(&m["ns"][1], &fresh["ns"][1], 103)
                && fits(&m["rss_B"][2], &fresh["rss_B"][2], 103)
                && fits(&m["wire_B"], &fresh["wire_B"], 97)
        });
    let input = metrics
        .each_ref()
        .map(|m| json!([m["ns"][0], m["ns"][1], m["rss_B"][2], m["wire_B"]]));
    let route = c.call(&json!([67, n, input]));
    assert_eq!(route[0], 67);
    assert_eq!(route[1], if accepted { 3 } else { 1 });
    assert_eq!(route[3], false);
    let met = ["ns", "rss_B"]
        .map(|key| old[key][0].as_u64().unwrap() / fresh[key][0].as_u64().unwrap() >= 1000);
    json!({"scope":[role,modern,n,width,repeat],"observed":metrics,"matched":verified[3],
        "input":sha(deals.as_bytes()),"route":route,"met":met})
}

pub(super) fn check(c: &mut Channel, smoke: bool) -> Value {
    let exe = ["WTN_BASE", "WTN_NEW"]
        .map(|key| Path::new(&env::var(key).unwrap()).canonicalize().unwrap());
    let binary = exe.each_ref().map(|f| sha(&fs::read(f).unwrap()));
    assert_ne!(binary[0], binary[1]);
    let mut rows = vec![];
    for role in ["--buyer", "--ledger-buyer"] {
        for modern in [false, true] {
            for (n, width, repeat) in [
                (1, 7, false),
                (17, 7, false),
                (256, 7, false),
                (256, 256, false),
                (256, 256, true),
            ] {
                if smoke && (n != 256 || width != 7) {
                    continue;
                }
                let case = Case {
                    modern,
                    role,
                    n,
                    width,
                    repeat,
                };
                let paths = [exe[0].as_path(), exe[1].as_path()];
                let mut row = trial(c, paths, case, 'o');
                let holdout = trial(c, paths, case, 'v');
                assert_ne!(row["input"], holdout["input"]);
                assert_ne!(row["matched"], holdout["matched"]);
                let profile = json!([
                    [binary[1], role, modern, n, width, repeat],
                    measurements(&row),
                    measurements(&holdout)
                ]);
                let decision = c.call(&json!([68, profile]));
                assert_eq!(decision[0], 68);
                assert_eq!(
                    decision[2],
                    if row["route"][1] == 3 && holdout["route"][1] == 3 {
                        3
                    } else {
                        1
                    }
                );
                let run = apply(c, paths, case, &profile, &decision);
                row["selection"] = decision;
                row["holdout"] = holdout;
                row["run"] = run;
                rows.push(row);
            }
        }
    }
    json!({"v":2,"binary":binary,"graph":[547,549,550,551,552,553,554,555],"application":{"clock":"warm_request_to_digest","paths":["base.serial","zyme.stdio+new.selected"],"samples":11,"warmup":3,"rss":null,"budget_timed":false},"protocol":["2025-11-25","2026-07-28"],
        "paths":["base.serial","new.serial","base.pipeline","new.batch"],
        "units":["p50","p95","max"],"warmup":5,"samples":[31,3],"rss":"cold_process_bulk_stdin",
        "clock":"session_to_checked_literals","wire":"request_response_without_lf","allowance":0,
        "dispatch":false,"retry":false,"consumed":false,"rows":rows})
}

fn measurements(row: &Value) -> Value {
    Value::Array(
        row["observed"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| json!([m["ns"][0], m["ns"][1], m["rss_B"][2], m["wire_B"]]))
            .collect(),
    )
}

fn execute(
    c: &mut Channel,
    host: &mut Channel,
    entry: &Value,
    batch: bool,
) -> (usize, usize, String) {
    let wanted = entry[3].as_array().unwrap();
    let mut step = c.call(entry);
    let mut count = 0;
    let mut clipped = 0;
    let mut at = 0;
    let key = step[1].clone();
    let budget = entry[1][4].as_u64().unwrap() as usize;
    loop {
        assert_eq!(step[0], 69, "{at} {step}");
        assert_eq!(step[1], key);
        assert_eq!(step[2], at);
        let call = &step[3];
        if call.is_null() {
            assert_eq!(at, wanted.len());
            return (count, clipped, key.as_str().unwrap().into());
        }
        assert!(at < wanted.len());
        assert_eq!(call["id"], at + 1);
        assert_eq!(call["method"], "tools/call");
        let params = &call["params"];
        let args = &params["arguments"];
        if batch {
            assert_eq!(params["name"], "reads");
            let ids = args["ids"].as_array().unwrap();
            assert!(!ids.is_empty() && at + ids.len() <= wanted.len());
            assert!(
                ids.iter()
                    .zip(&wanted[at..])
                    .all(|(id, expected)| *id == expected[0])
            );
            assert_eq!(args["same_text"] == true, entry[2][0][5] == true);
            assert_eq!(
                args["max_bytes"].as_u64().unwrap_or_default(),
                budget as u64
            );
        } else {
            assert_eq!(params["name"], "read");
            assert_eq!(args["id"], wanted[at][0]);
        }
        let reply = host.call(call);
        let page = &reply["result"]["structuredContent"];
        let used = if batch {
            if !page["next_index"].is_null() {
                clipped += 1;
            }
            page["items"].as_array().unwrap().len()
        } else {
            1
        };
        assert!(used > 0);
        at += used;
        count += 1;
        step = c.call(&json!([69, key, reply]));
    }
}

fn apply(
    c: &mut Channel,
    exe: [&Path; 2],
    case: Case<'_>,
    profile: &Value,
    decision: &Value,
) -> Value {
    let Case {
        modern,
        role,
        n,
        width,
        repeat,
    } = case;
    let Input {
        _stage,
        root,
        deals,
        ids,
        texts,
    } = case.input('r');
    let init = start(modern);
    let [mut base, mut new] =
        exe.map(|f| Client::open(&mut cmd(f, &root, role), &init, &[], false).c);
    let manifest = ids
        .iter()
        .zip(&texts)
        .map(|(id, t)| json!([id, sha(t.as_bytes()), t.len()]))
        .collect::<Vec<_>>();
    let batch = decision[2] == 3;
    let entry = |cap: usize| {
        json!([
            69,
            [profile[0][0], role, modern, decision[1], cap],
            profile,
            manifest
        ])
    };
    let unpaged = entry(0);
    let calls = if batch { 1 } else { n };
    let mut timings = [vec![], vec![]];
    let mut token = None;
    for r in 0..14 {
        for k in [r % 2, (r + 1) % 2] {
            let now = Instant::now();
            if k == 0 {
                for (i, row) in manifest.iter().enumerate() {
                    let query = send(modern, i + 1, "read", json!({"id":row[0]}));
                    base.input.write_all(&query).unwrap();
                    let mut line = Vec::new();
                    assert!(base.output.read_until(b'\n', &mut line).unwrap() > 0);
                    let reply = host::decode(&line);
                    assert_eq!(reply["id"], i + 1);
                    assert!(reply.get("error").is_none() && reply["result"]["isError"] != true);
                    let text = reply["result"]["structuredContent"]["value"]
                        .as_str()
                        .unwrap();
                    assert_eq!(text.len(), width);
                    assert_eq!(row[1], sha(text.as_bytes()));
                }
            } else {
                let (count, clipped, key) = execute(c, &mut new, &unpaged, batch);
                assert_eq!((count, clipped), (calls, 0));
                assert_eq!(token.get_or_insert(key.clone()), &key);
            }
            if r >= 3 {
                timings[k].push(now.elapsed().as_nanos() as u64);
            }
        }
    }
    let ns = timings.map(|mut v| {
        v.sort_unstable();
        [v[5], v[10]]
    });
    let paged = if batch {
        let budget = width + 4 + 16 * if repeat { 2 } else { width + 3 };
        let (pages, clipped, seal) = execute(c, &mut new, &entry(budget), true);
        assert_ne!(token.as_ref().unwrap(), &seal);
        assert!(clipped > 0 && pages > 1);
        json!([budget, pages, clipped, seal])
    } else {
        Value::Null
    };
    let mut bad = unpaged.clone();
    bad[3][0][1] = json!(sha(b"fault"));
    if repeat {
        for row in bad[3].as_array_mut().unwrap() {
            row[1] = json!(sha(b"fault"));
        }
    }
    let step = c.call(&bad);
    assert_eq!(step[0], 69);
    assert!(matches!(
        step[3]["params"]["name"].as_str(),
        Some("read" | "reads")
    ));
    let reply = new.call(&step[3]);
    let reject = json!([69, step[1], reply]);
    assert_eq!(c.call(&reject), json!([-1, 31, 0]));
    assert_eq!(c.call(&reject), json!([-1, 31, 0]));
    base.finish();
    new.finish();
    assert_eq!(host::history(&root), deals.as_bytes());
    assert!(fs::read(root.join("market.needs")).unwrap().is_empty());
    json!({"input":sha(deals.as_bytes()),"manifest":sha(&serde_json::to_vec(&manifest).unwrap()),"token":token,
        "calls":[n,calls],"checked":n,"paged":paged,"reject":2,"ns":ns,
        "faster":ns[1][0]*100<=ns[0][0]*97 && ns[1][1]*100<=ns[0][1]*103,
        "met":ns[0][0]/ns[1][0]>=1000})
}
