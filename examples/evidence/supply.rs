use super::{Channel, host, judge::sha};
use serde_json::{Value, json};
use std::{env, fs, path::Path, process::Command};

fn request() -> Vec<u8> {
    let mut bytes = host::line(
        &json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{
        "protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}),
    );
    bytes.extend(host::line(
        &json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
    ));
    for (i, (name, args)) in [
        ("claim", json!({"id":"n.leaf"})),
        ("read", json!({"id":"n.leaf"})),
        ("quote", json!({"need":"n"})),
        ("next", json!({"who":"ann"})),
        (
            "quotes",
            json!({"needs":["n"],"pick":{"payer":"ann","max_cost":7,"max_stake":7,"reserve":0,
            "sellers":["bea","ted","dan","cam"],"search_approved":true}}),
        ),
        ("audit", json!({})),
    ]
    .into_iter()
    .enumerate()
    {
        bytes.extend(host::line(
            &json!({"jsonrpc":"2.0","method":"tools/call","id":i+1,
            "params":{"name":name,"arguments":args}}),
        ));
    }
    bytes
}

fn command(exe: &Path, root: &Path) -> Command {
    let mut cmd = Command::new("/usr/bin/env");
    cmd.arg("-i")
        .arg(format!("HOME={}", root.display()))
        .arg(format!("LINES_CACHE={}/cache", root.display()))
        .arg(format!("LINES_KEYS={}/keys", root.display()))
        .arg(exe)
        .arg(root)
        .args(["mcp", "--as", "ann"]);
    cmd
}

#[derive(Copy, Clone, PartialEq)]
enum Case {
    Repair,
    Raw,
    Cap,
    Pending,
    Paid,
}

use Case::*;

impl Case {
    fn fixture(self, n: usize) -> (String, String) {
        let mut needs = String::from(
            "product leaf by bea gives a cost=4\nproduct raw by ted gives raw cost=2\nproduct slow by cam takes raw gives b cost=3\nproduct rapid by dan gives b cost=7\n",
        );
        needs.push_str(&format!("need n by ann wants a b cost<={}\n", self.cap()));
        if self != Raw {
            needs.push_str("retract raw by ted\n");
        }
        let mut deals = String::from(
            "deposit ann 100\ndeposit bea 60\ndeposit ted 60\ndeposit cam 60\ndeposit dan 60\noffer n.raw ann 2 ted\noffer n.slow ann 3 cam\noffer n.leaf ann 4 bea\nclaim n.leaf bea 4f4b\naccept n.leaf ann\ncancel n.raw ann\n",
        );
        if matches!(self, Pending | Paid) {
            deals.push_str("offer n.rapid ann 7 dan\n");
        }
        if self == Paid {
            deals.push_str("claim n.rapid dan 4f4b\naccept n.rapid ann\n");
        }
        deals.push_str(&"deposit idle 1\n".repeat(n));
        (needs, deals)
    }
    fn cap(self) -> u64 {
        if self == Cap { 13 } else { 40 }
    }
    fn read(self, raw: &[u8], new: bool) -> Value {
        let rows = host::lines(raw);
        assert_eq!(rows.len(), 7);
        for (i, r) in rows.iter().enumerate() {
            assert_eq!(r["id"], i);
            assert!(r["error"].is_null());
            if i != 3 {
                assert_ne!(r["result"]["isError"], true);
            }
        }
        let get = |i: usize| &rows[i]["result"]["structuredContent"];
        assert_eq!(get(1)["phase"], "paid");
        assert_eq!(get(1)["paid"]["gross"], 4);
        assert_eq!(get(2)["value"], "OK");
        assert_eq!(get(6)["adds_up"], true);
        assert_eq!(
            get(6)["places"]["held"],
            if self == Pending { 10 } else { 3 }
        );
        let cost = match (self, new) {
            (Raw, _) => 2,
            (Cap, _) | (Pending | Paid, true) => 0,
            (Repair, true) => 7,
            _ => 11,
        };
        let next = get(4)["instructions"].as_array().unwrap();
        assert_eq!(get(5)["eligible"], u64::from(matches!(cost, 2 | 7)));
        assert_eq!(get(5)["errors"], u64::from(cost == 0));
        if cost == 0 {
            assert_eq!(rows[3]["result"]["isError"], true);
            let text = rows[3]["result"]["content"][0]["text"].as_str().unwrap();
            assert!(text.starts_with(if self == Cap {
                "nobody makes raw"
            } else {
                "nothing is left to buy"
            }));
            assert!(
                next.iter()
                    .all(|x| !x.as_str().unwrap().starts_with("buy "))
            );
            return Value::Null;
        }
        let q = get(3);
        assert_eq!(q["cost"], cost);
        assert_eq!(q["stake"], cost);
        assert_eq!(q["payer"], "ann");
        assert_eq!(q["need"], "n");
        assert_eq!(next, &[format!("buy n # costs {cost}")]);
        if cost <= 7 {
            let winner = &get(5)["winner"];
            assert_eq!(winner["offers"], q["offers"]);
            assert_eq!(winner["cost"], q["cost"]);
            assert_eq!(winner["stake"], q["stake"]);
        }
        q.clone()
    }
    fn review(self, c: &mut Channel, rev: &str, quotes: &[Value; 2]) -> (Value, Value) {
        let mut active = vec![json!([1, 1, 4, 0, 1]), json!([2, 0, 3, 4, 2])];
        if matches!(self, Pending | Paid) {
            active.push(json!([3, u8::from(self == Paid), 7, 0, 2]));
        }
        let mut options = Vec::new();
        for q in quotes.iter().filter(|q| !q.is_null()) {
            let lines = q["offers"]
                .as_array()
                .unwrap()
                .iter()
                .map(|offer| match offer.as_str().unwrap() {
                    "offer n.rapid ann 7 dan" | "offer n.1.rapid ann 7 dan" => {
                        json!([4, 3, 7, 7, 0, 2])
                    }
                    "offer n.1.leaf ann 4 bea" => json!([5, 0, 4, 4, 0, 1]),
                    "offer n.1.raw ann 2 ted" => json!([6, 2, 2, 2, 0, 4]),
                    _ => panic!("unexpected offer"),
                })
                .collect::<Vec<_>>();
            let option = json!([rev, q["quote_id"], lines]);
            if !options.contains(&option) {
                options.push(option);
            }
        }
        let balance = if active.len() == 3 { 86 } else { 93 };
        for q in quotes.iter().filter(|q| !q.is_null()) {
            assert_eq!(q["balance"], balance);
        }
        let frame = json!([
            65,
            rev,
            [0, 3, self.cap(), balance, 0, 7, 7, 15],
            active,
            options
        ]);
        let out = c.call(&frame);
        assert_eq!(out[0], 65);
        let (decision, rows) = match self {
            Repair => (
                json!([1, 1, false]),
                json!([[0, 20, 11, 11, 2], [1, 0, 7, 7, 0]]),
            ),
            Raw => (json!([1, 0, false]), json!([[0, 0, 2, 2, 0]])),
            Cap => (json!([2, null, false]), json!([])),
            Pending | Paid => (json!([0, null, false]), json!([[0, 20, 11, 11, 3]])),
        };
        assert_eq!(out[1], decision);
        assert_eq!(out[3], rows);
        assert_eq!(out[4][0], rev);
        (frame, out)
    }
}

pub(super) fn stats(mut x: Vec<u64>) -> Value {
    x.sort_unstable();
    let n = x.len();
    json!([x[n / 2], x[(95 * n).div_ceil(100) - 1], x[n - 1]])
}

pub(super) fn check(c: &mut Channel) -> Value {
    let input = request();
    let exe = ["WTN_BASE", "WTN_NEW"]
        .map(|name| Path::new(&env::var(name).unwrap()).canonicalize().unwrap());
    let files = exe.each_ref().map(|path| sha(&fs::read(path).unwrap()));
    assert_ne!(files[0], files[1]);
    let mut records = Vec::new();
    for (case, label) in [
        (Repair, "repair"),
        (Raw, "raw"),
        (Cap, "cap"),
        (Pending, "pending"),
        (Paid, "paid"),
    ] {
        for n in if matches!(case, Repair | Raw) {
            &[0, 64, 4096][..]
        } else {
            &[0][..]
        } {
            let stage = host::Stage::new();
            let (needs, deals) = case.fixture(*n);
            let root = ["a", "b"].map(|x| stage.dir(x));
            let rev = sha(&host::line(&json!([needs, deals])));
            for p in &root {
                fs::write(p.join("market.needs"), &needs).unwrap();
                fs::write(p.join("market.deals"), &deals).unwrap();
            }
            let bytes = [0, 1].map(|i| host::run(&mut command(&exe[i], &root[i]), &input));
            let quotes = [0, 1].map(|i| case.read(&bytes[i], i == 1));
            let same = bytes[0] == bytes[1];
            assert_eq!(same, matches!(case, Raw | Cap));
            let (frame, review) = case.review(c, &rev, &quotes);
            let mut perf = Value::Null;
            if matches!(case, Raw | Repair) {
                let mut times = [vec![], vec![]];
                let mut peaks = [vec![], vec![]];
                let mut wins = 0u32;
                for k in 0..25 {
                    let rss = k >= 20;
                    for i in [k % 2, 1 - k % 2] {
                        let (data, measure) =
                            host::observe(&mut command(&exe[i], &root[i]), &input, rss);
                        host::check_bytes(&bytes[i], &data);
                        if rss {
                            peaks[i].push(measure);
                        } else {
                            times[i].push(measure);
                        }
                    }
                    if !rss && times[1][k] < times[0][k] {
                        wins += 1;
                    }
                }
                perf = json!({"ns":times.map(stats),"rss_B":peaks.map(stats),"wins":wins});
            }
            for p in &root {
                assert_eq!(host::history(p), deals.as_bytes());
                assert_eq!(fs::read(p.join("market.needs")).unwrap(), needs.as_bytes());
            }
            records.push(json!({"case":label,"extra":n,"same":same,"input":rev,
                "out":host::digest(&[&bytes[0],&bytes[1]]),"cost":quotes.map(|q|q["cost"].clone()),
                "frame":frame,"review":review,"pair":perf}));
        }
    }
    json!({"v":1,"graph":[541,545,544,546],"binary":files,"request":sha(&input),
        "protocol":["claim","read","quote","next","quotes","audit"],"units":["p50","p95","max"],
        "scope":"wtn_mcp_process_warm_fs","compare":"same_bytes_only","samples":[20,5],"rows":records})
}
