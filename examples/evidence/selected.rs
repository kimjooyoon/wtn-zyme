use super::{Channel, host, judge::sha, supply::stats};
use serde_json::{Value, json};
use std::{env, fs, path::Path, process::Command};

fn single(exe: &Path, root: &Path) -> Command {
    quote(exe, root, "n")
}

pub(super) fn command(exe: &Path, root: &Path, op: &str, name: &str) -> Command {
    let mut cmd = Command::new("/usr/bin/env");
    cmd.arg("-i")
        .arg(format!("HOME={}", root.display()))
        .arg(format!("LINES_CACHE={}/cache", root.display()))
        .arg(format!("LINES_KEYS={}/keys", root.display()))
        .arg(exe)
        .arg(root)
        .args([op, name]);
    cmd
}

pub(super) fn quote(exe: &Path, root: &Path, name: &str) -> Command {
    command(exe, root, "quote", name)
}

fn project(q: &Value, rev: &str, cycle: bool) -> Value {
    let mut cost = 0;
    let mut rows = Vec::new();
    for offer in q["offers"].as_array().unwrap() {
        let row = match offer.as_str().unwrap() {
            "offer n.solo ann 3 sam" => [1, 0, 3, 3, 0, 1],
            "offer n.convert ann 2 cy" => [2, 1, 2, 2, 1, 4],
            "offer n.pair ann 4 bob" => [3, 2, 4, 4, if cycle { 4 } else { 0 }, 3],
            _ => panic!(),
        };
        rows.push(row);
        cost += row[2];
    }
    assert_eq!(q["cost"], cost);
    assert_eq!(q["stake"], cost);
    assert_eq!(q["payer"], "ann");
    assert_eq!(q["need"], "n");
    assert_eq!(q["refused"].is_null(), q["quote_id"].is_string());
    json!([rev, q["quote_id"], rows])
}

fn measurements(exe: &[impl AsRef<Path>; 2], roots: &[impl AsRef<Path>; 2], exact: &[u8]) -> Value {
    let mut series = [vec![], vec![]];
    let mut peaks = [vec![], vec![]];
    for k in 0..25 {
        for i in [k % 2, 1 - k % 2] {
            let mut cmd = single(exe[i].as_ref(), roots[i].as_ref());
            let (output, measure) = host::observe(&mut cmd, &[], k >= 20);
            host::check_bytes(exact, &output);
            if k < 20 {
                series[i].push(measure)
            } else {
                peaks[i].push(measure)
            }
        }
    }
    json!({"ns":series.map(stats),"rss_B":peaks.map(stats)})
}

fn bound(c: &mut Channel, exe: &[impl AsRef<Path>; 2]) -> Value {
    let x = format!("sha256-{}", sha(b"x"));
    let needs = format!(
        "product pair by bob gives {x} y cost=4\nproduct convert by cy takes {x} gives z cost=2\nproduct solo by sam gives {x} cost=3\nneed n by ann wants y z cost<=9\n"
    );
    let deals = "deposit ann 18\ndeposit bob 40\ndeposit cy 40\ndeposit sam 40\njudge judy\n";
    let rev = sha(&host::line(&json!([needs, deals])));
    let stage = host::Stage::new();
    let raw = [0, 1].map(|i| {
        let p = stage.dir(["a", "b"][i]);
        fs::write(p.join("market.needs"), &needs).unwrap();
        fs::write(p.join("market.deals"), deals).unwrap();
        let out = host::run(&mut single(exe[i].as_ref(), &p), &[]);
        assert_eq!(host::history(&p), deals.as_bytes());
        assert_eq!(fs::read(p.join("market.needs")).unwrap(), needs.as_bytes());
        out
    });
    host::check_bytes(&raw[0], &raw[1]);
    let q = host::decode(&raw[0]);
    assert_eq!(
        q["offers"],
        json!([
            format!("offer n.solo ann 3 sam {x}"),
            "offer n.convert ann 2 cy",
            "offer n.pair ann 4 bob"
        ])
    );
    assert_eq!(q["cost"], 9);
    assert_eq!(q["stake"], 6);
    assert_eq!(q["balance"], 18);
    assert!(q["quote_id"].is_string() && q["refused"].is_null());
    let lines = [[1, 0, 3, 0, 0, 1], [2, 1, 2, 2, 1, 4], [3, 2, 4, 4, 0, 3]];
    let frame = json!([
        65,
        2,
        rev,
        [0, 6, 9, 18, 0, 9, 9, 7],
        [],
        [0, 0],
        [rev, q["quote_id"], lines],
        null
    ]);
    let answer = c.call(&frame);
    assert_eq!(answer, json!([65, 2, [0, 64, false, false], [], [], null]));
    json!({"input":rev,"out":host::digest(&[&raw[0],&raw[1]]),"cost":q["cost"],"stake":q["stake"],"step":[frame,answer]})
}

pub(super) fn fixture(cash: u64, goals: &str, takes: &str) -> (String, String) {
    let needs = format!(
        "product pair by bob {takes}gives x y cost=4\nproduct convert by cy takes x gives z cost=2\nproduct solo by sam gives x cost=3\nneed n by ann wants {goals} cost<=9\n"
    );
    let deals = format!("deposit ann {cash}\ndeposit bob 40\ndeposit cy 40\ndeposit sam 40\n");
    (needs, deals)
}

pub(super) fn run(c: &mut Channel) -> Value {
    let exe =
        ["WTN_BASE", "WTN_NEW"].map(|k| Path::new(&env::var(k).unwrap()).canonicalize().unwrap());
    let binary = exe.each_ref().map(|p| sha(&fs::read(p).unwrap()));
    assert_ne!(binary[0], binary[1]);
    let mut rows = Vec::new();
    for (case, cash, goals, takes) in [
        ("short", 12, "y z", ""),
        ("funded", 18, "y z", ""),
        ("ready", 18, "z y", ""),
        ("cycle", 18, "y z", "takes z "),
    ] {
        let cycle = case == "cycle";
        let (needs, deals) = fixture(cash, goals, takes);
        let rev = sha(&host::line(&json!([needs, deals])));
        let stage = host::Stage::new();
        let roots = ["a", "b"].map(|label| stage.dir(label));
        let raw = [0, 1].map(|i| {
            let p = &roots[i];
            fs::write(p.join("market.needs"), &needs).unwrap();
            fs::write(p.join("market.deals"), &deals).unwrap();
            host::run(&mut single(&exe[i], p), &[])
        });
        let quotes = raw.each_ref().map(|data| host::decode(data));
        for q in &quotes {
            assert_eq!(q["balance"], cash);
        }
        let [old, new] = quotes.each_ref().map(|q| project(q, &rev, cycle));
        let changed = matches!(case, "short" | "funded");
        let cost = quotes.each_ref().map(|q| q["cost"].as_u64().unwrap());
        let count = quotes
            .each_ref()
            .map(|q| q["offers"].as_array().unwrap().len());
        assert_eq!(raw[0] != raw[1], changed);
        assert_eq!(
            cost,
            [
                if case == "ready" { 6 } else { 9 },
                if cycle { 9 } else { 6 }
            ]
        );
        assert_eq!(
            count,
            [
                if case == "ready" { 2 } else { 3 },
                if cycle { 3 } else { 2 }
            ]
        );
        assert_eq!(old[1].is_null(), case == "short");
        assert!(new[1].is_string());
        let mask = (1 << count[0]) - 1;
        let mut frame = json!([
            65,
            2,
            rev,
            [0, 6, 9, cash, 0, 9, 9, 7],
            [],
            [1, mask],
            old,
            null
        ]);
        let answer = c.call(&frame);
        let mut steps = vec![json!([frame, answer])];
        let mut metrics = Value::Null;
        if changed {
            assert_eq!(answer[2], json!([1, 0, false, false]));
            assert_eq!(answer[3], json!([2, 1]));
            assert_eq!(answer[4], json!([cost, cost]));
            frame[7] = json!([answer[5], new]);
            let matched = c.call(&frame);
            assert_eq!(matched[2], json!([2, 0, false, false]));
            assert_ne!(answer[5], matched[5]);
            steps.push(json!([frame, matched]));
        } else {
            assert_eq!(answer[2], json!([0, 128, false, false]));
            metrics = measurements(&exe, &roots, &raw[0]);
        }
        for p in &roots {
            assert_eq!(host::history(p), deals.as_bytes());
            assert_eq!(fs::read(p.join("market.needs")).unwrap(), needs.as_bytes());
        }
        rows.push(
            json!({"case":case,"input":rev,"out":host::digest(&[&raw[0],&raw[1]]),
            "cost":cost,"orders":count,"steps":steps,"pair":metrics}),
        );
    }
    json!({"v":2,"graph":[637,638,641],"binary":binary,"rows":rows,"bound":bound(c,&exe),"samples":[20,5],"units":["p50","p95","max"],
           "scope":"wtn_quote_process_warm_fs","compare":"same_bytes_only","dispatch":false,"retry":false})
}
