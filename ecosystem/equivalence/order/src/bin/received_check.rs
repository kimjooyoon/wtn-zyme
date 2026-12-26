use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{Seek, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
    time::Instant,
};

#[path = "received/check.rs"]
mod direct;
#[path = "received/meter.rs"]
mod meter;

const HOST: &[u8] = include_bytes!("../../../question.json");
const SPEC: &[u8] = include_bytes!("../../received.json");
const CASES: &[u8] = include_bytes!("../../received.cases.json");
const NAMES: [&str; 2] = ["market.needs", "market.deals"];
include!("received_check/inputs.rs");
include!("received_check/evidence.rs");
include!("received_check/samples.rs");
fn score(a: u64, b: u64, limit: u64) -> Value {
    assert!(a > 0 && b > 0);
    json!([a, b, limit, a / b >= limit])
}

fn run(lab: &Lab) -> Value {
    let before = lab.stamp();
    let mut seen = Results::default();
    let list = names(lab.cases["ids"].as_array().unwrap());
    let seed = lab.setup(lab.host["deposit"][1].as_u64().unwrap());
    let gross = lab.host["review"][0].as_u64().unwrap();
    let (paid, key) = lab.pay(&seed, 0, gross);
    assert_eq!(paid, lab.pay(&seed, 1, gross).0);
    let (offered, first) = lab.first(&paid);
    let change = |docs: &Seed, line: &str| {
        let d = Root::new(docs);
        d.add(&lab.wtn, line);
        d.read()
    };
    let retract = "retract ocr2 by mina";
    let unpaid = change(&seed, retract);
    let after = change(&paid, retract);
    let held = change(&seed, &format!("offer {key} pool 20"));
    let other = lab.pay(&seed, 2, gross).0;
    let extra = Root::new(&paid);
    for item in lab.cases["extra"].as_array().unwrap() {
        lab.publish(
            &extra,
            2,
            item[0].as_str().unwrap(),
            item[1].as_str().unwrap(),
        );
    }
    for item in lab.cases["other"].as_array().unwrap() {
        extra.add(&lab.wtn, item.as_str().unwrap());
    }
    let more = extra.read();
    let mut history = Vec::new();
    for (tag, docs) in [&seed, &paid, &first, &unpaid, &after, &held, &other, &more]
        .into_iter()
        .enumerate()
    {
        let mut answers = Vec::new();
        for a in lab.cases["actor"].as_array().unwrap() {
            answers.push(lab.compare(&mut seen, tag, docs, a.as_u64().unwrap() as usize, &list));
        }
        history.push(answers);
    }
    assert_eq!(history[1], history[2]);
    assert_ne!(history[0], history[3]);
    assert_ne!(history[1], history[4]);
    assert_ne!(history[1], history[6]);
    let bank = lab.setup(1_000_000_000);
    let trio = schedule(
        lab.host["questions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v[0].as_str().unwrap().to_owned()),
    );
    for amount in lab.cases["amount"].as_array().unwrap() {
        let pair = lab.pay(&bank, 0, amount.as_u64().unwrap()).0;
        for actor in [2, 4] {
            lab.compare(&mut seen, 8, &pair, actor, &trio);
        }
    }
    let max = schedule((0..128).map(|i| format!("{}{i:03}", "x".repeat(497))));
    lab.compare(&mut seen, 9, &paid, 2, &max);
    let mut metrics = Vec::new();
    for size in lab.cases["bench"].as_array().unwrap() {
        let count = size.as_u64().unwrap() as usize;
        let d = Root::new(&paid);
        let mut ids = trio.iter().map(|(_, id)| id.clone()).collect::<Vec<_>>();
        let mut append = String::new();
        for i in ids.len()..count {
            let id = format!("ocr{}", i + 1);
            let text = &lab.host["questions"][i % 2][2];
            append.push_str(&format!("add complaint {id} by mina {text}\n"));
            ids.push(id)
        }
        if !append.is_empty() {
            assert!(
                d.batch(&lab.wtn, &append)
                    .iter()
                    .all(|row| row == &json!({"added":1}))
            );
        }
        let calls = schedule(ids);
        let docs = d.read();
        let reply = lab.compare(&mut seen, 10, &docs, 2, &calls);
        assert_eq!(seen.proof.last().unwrap()[5], 1);
        assert_eq!(
            seen.proof.last().unwrap()[6],
            lab.host["expected"]["paid"][1]
        );
        metrics.push(lab.measure(&docs, &calls, &reply));
    }
    let faults = lab.rejects(&paid);
    assert!(seen.classes.iter().all(|&n| n > 0));
    let anchor = deals::hash(&serde_json::to_vec(&seen.proof).unwrap());
    let records = json!({"sha256":anchor,"rows":seen.n,"groups":seen.proof.len(),"bytes":seen.bytes,"classes":seen.classes,"faults":faults});
    assert_eq!(records, lab.cases["expected"]);
    let inspection = direct::check(lab, &paid, &offered, &first, &key);
    assert_eq!(before, lab.stamp());
    json!({
        "checks":records,"inspection":inspection,"clock":lab.cases["clock"],"measure":metrics,
        "candidate":lab.linked.as_ref().map(|(_,d)|d),"wtn":lab.cases["reference"],
        "loaded":[before[0],before[1]],"paired":lab.linked.is_some(),
        "scope":lab.cases["scope"],"credit":lab.cases["credit"],
        "external_income":null,"net_income":null,"sha256":deals::hash(SPEC)
    })
}

fn main() {
    let lab = Lab::open();
    let mut selector = env::args_os().skip(1);
    let mode = selector.next();
    let scope = selector.next();
    assert!(selector.next().is_none());
    let report = match mode {
        Some(tag) if tag == "25" && scope.as_deref() == Some(std::ffi::OsStr::new("1")) => {
            direct::reorder::route::current(&lab, 25)
        }
        _ if scope.is_some() => panic!(),
        Some(tag) if tag == "26" => direct::reorder::route::current(&lab, 26),
        None => run(&lab),
        Some(tag) if tag == "18" => direct::reorder::route::verify(&lab, 18),
        Some(tag) if tag == "19" => direct::reorder::route::verify(&lab, 19),
        Some(tag) if tag == "20" => direct::reorder::route::verify(&lab, 20),
        Some(tag) if tag == "21" => direct::reorder::route::verify(&lab, 21),
        Some(tag) if tag == "22" => direct::reorder::route::verify(&lab, 22),
        Some(tag) if tag == "23" => direct::reorder::route::verify(&lab, 23),
        Some(tag) if tag == "24" => direct::reorder::route::verify(&lab, 24),
        Some(tag) if tag == "25" => direct::reorder::route::verify(&lab, 25),
        _ => panic!(),
    }
    .to_string();
    assert!(report.len() < 4096);
    println!("{report}");
}
