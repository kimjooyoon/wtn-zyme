#[path = "../matched/fixture.rs"]
pub mod fixture;
#[path = "../matched/host.rs"]
mod host;
#[path = "../rewards/model.rs"]
mod model;
#[path = "../matched/transport.rs"]
mod transport;

use fixture::{Access, View};
use host::Host;
use model::{Evidence, Journal};
use serde_json::{Value, from_value, json};
use std::io::Write as _;
use std::process::{Command, Stdio};
use std::{env, fs, path::PathBuf};
use wtn_zyme::{
    Agent,
    book::{Event, Receipt},
};

type Snapshot = [u64; 12];
type Call = (usize, Event, Receipt);
type Raw = ([u64; 11], [u64; 8], Receipt);
type Reply = (Snapshot, Snapshot, Snapshot, Vec<usize>, usize, Vec<Call>);

fn capture(i: usize, level: &str) -> Value {
    let result = Command::new(env::var_os("FLOW_CAPTURE").unwrap())
        .arg(i.to_string())
        .arg(if i == 0 { level } else { "0" })
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let mut data: Value = serde_json::from_slice(&result.stdout).unwrap();
    let scope: Value = serde_json::from_str(include_str!("../rewardflow/scope.json")).unwrap();
    assert_eq!(data["rust"], scope["rust"]);
    data["selected"].take()
}

struct Restored {
    log: Vec<Event>,
    bytes: Vec<u8>,
    before: Snapshot,
    after: Snapshot,
    forgotten: Snapshot,
    codes: Vec<usize>,
}

fn restore(row: &Value, e: Evidence) -> Restored {
    let initial: Snapshot = from_value(row[5].clone()).unwrap();
    let mut journal = Journal::new(initial[0], initial[1]);
    let incoming: Vec<Raw> = from_value(row[2].clone()).unwrap();
    assert_eq!(
        Evidence::new(initial[0], initial[1], e.paid[5]).row,
        incoming[0].2
    );
    let prior: Vec<_> = incoming
        .into_iter()
        .map(|(review, paid, row)| journal.record(Evidence { review, paid, row }))
        .collect();
    assert_eq!(json!(prior), row[3]);
    let at = journal.snapshot();
    assert_eq!(json!(at), row[6]);
    let [source, _, _, payer, who, gross, _, _] = e.paid;
    let event = [7, payer, who, gross];
    let refreshed = journal.book.clone().apply(event).unwrap();
    let follow = [
        e,
        Evidence {
            row: refreshed,
            ..e
        },
    ];
    let expected = follow.map(|p| journal.record(p));
    let tail = follow.map(|p| (p.review, p.paid, p.row));
    let keys: Vec<(u64, u64)> = from_value(row[4].clone()).unwrap();
    let calls: Vec<Call> = from_value(row[7].clone()).unwrap();
    let bytes: Vec<_> = std::iter::once(source)
        .chain(keys.iter().map(|k| k.1))
        .flat_map(u64::to_le_bytes)
        .collect();
    let request = rmp_serde::to_vec(&(source, keys, &calls, &bytes, tail)).unwrap();
    let mut worker = Command::new(env::var_os("RESUME_WORKER").unwrap())
        .arg("1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    worker.stdin.take().unwrap().write_all(&request).unwrap();
    let reply = worker.wait_with_output().unwrap();
    assert!(reply.status.success());
    let (before, after, forgotten, codes, _, trace): Reply =
        rmp_serde::from_slice(&reply.stdout).unwrap();
    assert_eq!(at, before);
    assert_eq!(expected, codes.as_slice());
    assert_eq!(journal.snapshot(), after);
    let mut issued = calls.clone();
    if codes[0] == 0 {
        issued.push((issued.len(), event, e.row));
    }
    assert_eq!(trace, issued);
    Restored {
        log: calls.into_iter().map(|x| x.1).collect(),
        bytes,
        before,
        after,
        forgotten,
        codes,
    }
}

fn observe(hosts: &[Host; 2], log: &[Event], expected: Snapshot, agent: &mut Agent) -> View {
    let v = host::observe(hosts, log, &[1, 2], agent);
    for (i, &(total, earned)) in v.fields.iter().enumerate() {
        let earned = earned.unwrap_or(total);
        assert_eq!([total - earned, earned], expected[i * 2..i * 2 + 2]);
    }
    assert_eq!(v.totals, expected[8..11]);
    assert_eq!(expected[..11].iter().sum::<u64>(), 1000);
    v
}

fn row(v: &View) -> Value {
    json!([v.fields, v.totals])
}

fn pair(i: usize, level: &str) -> (Value, String) {
    let a = 3 * i;
    let b = a + 1;
    let prefix = capture(a, level);
    let current = capture(b, level);
    let (review, paid, row_b): Raw = from_value(current[2][1].clone()).unwrap();
    let e = Evidence {
        review,
        paid,
        row: row_b,
    };
    let old = restore(&prefix, e);
    let fresh = restore(&current, e);
    let [_, _, _, payer, to, gross, fee, net] = e.paid;
    let es = [[7, payer, to, gross]];
    assert_eq!(old.codes, [0, 2]);
    assert_eq!(fresh.codes, [2, 2]);
    assert_eq!(old.after, fresh.before);
    assert_eq!(fresh.after, fresh.before);
    assert_eq!(fresh.log, [old.log.as_slice(), &es].concat());
    let mut agent = Agent::open(None).unwrap();
    let (program, _, _) = fixture::program(&mut agent);
    let (_, compiled) = fixture::compiled(&program, &[(1, es[0])]);
    assert_eq!(compiled, es);
    let matched: Value = serde_json::from_str(include_str!("../matched/scope.json")).unwrap();
    let base: Access = from_value(matched["access"].clone()).unwrap();
    let limit: Access = [128, 1, 1, 0, 65535, 2, 2, 100, 100, 1];
    let mut denied = limit;
    denied[7] -= 1;
    let hosts = [Host::new(70), Host::new(72)];
    assert_eq!(host::write(&hosts, &[], &[], base, &old.log), None);
    let before = observe(&hosts, &old.log, old.before, &mut agent);
    let granted = host::write(&hosts, &old.log, &old.log, limit, &compiled);
    assert_eq!(granted, None);
    let committed = observe(&hosts, &fresh.log, fresh.before, &mut agent);
    let stale = host::write(&hosts, &fresh.log, &old.log, limit, &compiled);
    assert_eq!(stale, Some((19, 0)));
    assert_eq!(
        committed,
        observe(&hosts, &fresh.log, fresh.before, &mut agent)
    );
    let cut = host::write(&hosts, &fresh.log, &old.log, denied, &compiled);
    assert_eq!(cut, Some((18, 0)));
    assert_eq!(
        committed,
        observe(&hosts, &fresh.log, fresh.before, &mut agent)
    );
    let bypass = host::write(&hosts, &fresh.log, &fresh.log, limit, &compiled);
    assert_eq!(bypass, None);
    let duplicate = [fresh.log.as_slice(), &compiled].concat();
    let repeated = observe(&hosts, &duplicate, fresh.forgotten, &mut agent);
    assert_eq!(repeated.fields[0].0 + gross, committed.fields[0].0);
    assert_eq!(repeated.fields[1].0, committed.fields[1].0 + net);
    assert_eq!(
        repeated.totals[0] + repeated.totals[1],
        committed.totals[0] + committed.totals[1] + fee
    );
    let outcomes = [granted, stale, cut, bypass];
    let spec: Value = serde_json::from_str(include_str!("scope.json")).unwrap();
    let contract = &spec["contract"];
    assert_eq!(json!(limit), contract["access"]);
    assert_eq!(json!([7, denied[7]]), contract["cut"]);
    assert_eq!(json!(outcomes), contract["observed"]);
    assert_eq!(json!(old.codes), contract["prior"]);
    assert_eq!(json!(fresh.codes), contract["current"]);
    let statuses = outcomes
        .map(|f| {
            f.map_or_else(
                || "none".to_string(),
                |(code, i)| format!("some ({code},{i})"),
            )
        })
        .join(",");
    let proof = format!(
        "def p{i} : Sample := ⟨{:?},{:?},{},{:?},{:?},[{statuses}],{},{},{}⟩\ntheorem bound{i} : Verified packet c{a} c{b} p{i} := verify compiledPacket.1 compiledPacket.2 (by decide +kernel)\nrun_cmd Rewards.audit [\x60\x60bound{i}]\n",
        old.bytes,
        fresh.bytes,
        e.lean(),
        old.codes,
        fresh.codes,
        fixture::fields(&before),
        fixture::fields(&committed),
        fixture::fields(&repeated)
    );
    (
        json!([
            [a, b],
            old.log,
            old.bytes,
            fresh.bytes,
            compiled,
            old.codes,
            fresh.codes,
            outcomes,
            row(&before),
            row(&committed),
            row(&repeated)
        ]),
        proof,
    )
}

fn main() {
    let args: Vec<_> = env::args().collect();
    if args.len() == 4 {
        assert_eq!(args[3], "1");
        let pair = pair(args[1].parse().unwrap(), &args[2]);
        println!("{}", serde_json::to_string(&pair).unwrap());
        return;
    }
    assert_eq!(args.len(), 3);
    let source: Value = serde_json::from_str(include_str!("../rewardflow/scope.json")).unwrap();
    let pairs = source["rust"]["pairs"].as_u64().unwrap() as usize;
    let mut proofs = String::from(
        "import LiveRewardFlow\nimport LiveBinding\nnamespace RewardRevision\nopen RewardFlow\n",
    );
    let mut cases = Vec::new();
    for i in 0..pairs {
        let path = PathBuf::from(env::var_os("MATCH_ROOT").unwrap()).join(format!("pair{i}"));
        fs::create_dir(&path).unwrap();
        let out = Command::new(env::current_exe().unwrap())
            .arg(i.to_string())
            .arg(&args[2])
            .arg("1")
            .env("MATCH_ROOT", path)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let (report, proof): (Value, String) = serde_json::from_slice(&out.stdout).unwrap();
        cases.push(report);
        proofs.push_str(&proof);
    }
    proofs.push_str("end RewardRevision\n");
    if args[2] == "1" {
        fs::write(env::var_os("REVISION_CASES").unwrap(), proofs).unwrap();
    }
    let ledgers = 2 * cases.len();
    let mut report = json!({"rust":{"pairs":cases.len(),"ledgers":ledgers,"restores":2*cases.len(),
        "fresh":ledgers,"stale":ledgers,"scope":ledgers,"refreshed":cases.len(),"counterexamples":ledgers}});
    if !args[1].is_empty() {
        report["selected"] = cases[args[1].parse::<usize>().unwrap()].clone();
    }
    println!("{report}");
}
