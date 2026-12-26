#[path = "../matched/fixture.rs"]
pub mod fixture;

use serde_json::{Value, from_value, json};
use std::env;
use std::fmt::Write as _;
use std::io::{self, Write as _};
use std::process::{Command, Stdio};
use wtn_zyme::{
    Agent,
    book::{Book, Event, Receipt},
};

type Key = (u64, u64);
type Call = (usize, Event, Receipt);
type Raw = ([u64; 11], [u64; 8], Receipt);
type Snapshot = [u64; 12];
type Request = (u64, Vec<Key>, Vec<Call>, Vec<u8>, Vec<Raw>);
type Answer = (Snapshot, Snapshot, Snapshot, Vec<usize>, usize, Vec<Call>);

mod model {
    include!("../rewards/model.rs");

    pub(super) fn restore(
        source: u64,
        book: &Book,
        transfers: usize,
        trusted: &[super::Key],
        bytes: &[u8],
    ) -> Option<Journal> {
        let (fields, extra) = bytes.as_chunks::<8>();
        let (head, ids) = fields.split_first()?;
        if !extra.is_empty() || u64::from_le_bytes(*head) != source || ids.len() != transfers {
            return None;
        }
        let keys = ids
            .iter()
            .map(|x| (source, u64::from_le_bytes(*x)))
            .collect::<Vec<_>>();
        let seen: BTreeSet<_> = keys.iter().copied().collect();
        if seen.len() != keys.len() || keys != trusted {
            return None;
        }
        Some(Journal {
            book: book.clone(),
            seen,
        })
    }
}

use model::{Evidence, Journal};

fn encode(source: u64, keys: &[Key]) -> Vec<u8> {
    std::iter::once(source)
        .chain(keys.iter().map(|k| k.1))
        .flat_map(u64::to_le_bytes)
        .collect()
}

fn evidence((review, paid, row): Raw) -> Evidence {
    Evidence { review, paid, row }
}

fn child((source, keys, log, bytes, tail): Request) -> Answer {
    let mut agent = Agent::open(None).unwrap();
    let mut events: Vec<_> = log.iter().map(|x| x.1).collect();
    let rows: Vec<_> = log.iter().map(|x| x.2).collect();
    assert_eq!(
        agent.request(&json!([38, events])).unwrap(),
        json!([38, rows])
    );
    let mut book = Book::default();
    let mut transfers = 0;
    for (i, &(index, event, row)) in log.iter().enumerate() {
        assert_eq!(i, index);
        assert_eq!(book.apply(event).unwrap(), row);
        transfers += usize::from(event[0] == 7);
    }
    let open =
        |trusted: &[Key], data: &[u8]| model::restore(source, &book, transfers, trusted, data);
    let mut restored = open(&keys, &bytes).unwrap();
    let mut rejected = 0;
    let mut refuse = |trusted: &[Key], data: &[u8]| {
        assert!(open(trusted, data).is_none());
        rejected += 1;
    };
    for i in 0..bytes.len() {
        refuse(&keys, &bytes[..i]);
        for bit in 0..8 {
            let mut mutation = bytes.clone();
            mutation[i] ^= 1 << bit;
            refuse(&keys, &mutation);
        }
    }
    for n in 1..=8 {
        refuse(&keys, &[bytes.as_slice(), &[0u8; 8][..n]].concat())
    }
    let old = &keys[..keys.len() - 1];
    refuse(old, &encode(source, old));
    if keys.len() > 1 {
        let mut order = keys.clone();
        order.reverse();
        refuse(&keys, &encode(source, &order));
        let duplicate = vec![keys[0]; keys.len()];
        refuse(&duplicate, &encode(source, &duplicate));
    }
    let before = restored.snapshot();
    let mut lost = Journal::new(0, 0);
    lost.book = book;
    assert_eq!(&lost.snapshot()[..11], &before[..11]);
    assert_eq!(lost.record(evidence(tail[1])), 0);
    let mut codes = vec![];
    let mut checked = log;
    for e in tail {
        let pre = restored.snapshot();
        let cursor = restored.book.len();
        let status = restored.record(evidence(e));
        if status != 0 {
            assert_eq!(pre, restored.snapshot());
            assert_eq!(cursor, restored.book.len());
        } else {
            let [_, _, _, payer, recipient, gross, _, _] = e.1;
            let event = [7, payer, recipient, gross];
            checked.push((events.len(), event, e.2));
            events.push(event);
        }
        codes.push(status);
    }
    let spec: Value = serde_json::from_str(include_str!("../../../streams/1.json")).unwrap();
    let answer = agent.request(&json!([43, spec, events, 2])).unwrap();
    let n = events.len();
    assert_eq!(answer[0], 43);
    assert_eq!(answer[4][4], json!([]));
    assert_eq!(
        answer[5],
        json!([41, [], checked.last().unwrap().2, n, n, checked, answer[3]])
    );
    let captured = from_value(answer[5][5].clone()).unwrap();
    (
        before,
        restored.snapshot(),
        lost.snapshot(),
        codes,
        rejected,
        captured,
    )
}

fn cold(request: &Request) -> Answer {
    let mut worker = Command::new(env::current_exe().unwrap())
        .arg("1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    worker
        .stdin
        .take()
        .unwrap()
        .write_all(&rmp_serde::to_vec(request).unwrap())
        .unwrap();
    let response = worker.wait_with_output().unwrap();
    assert!(response.status.success());
    rmp_serde::from_slice(&response.stdout).unwrap()
}

fn capture(i: usize, level: &str) -> Value {
    let response = Command::new(env::var_os("FLOW_CAPTURE").unwrap())
        .arg(i.to_string())
        .arg(if i == 0 { level } else { "0" })
        .output()
        .unwrap();
    assert!(
        response.status.success(),
        "{}",
        String::from_utf8_lossy(&response.stderr)
    );
    let mut packet: Value = serde_json::from_slice(&response.stdout).unwrap();
    let scope: Value = serde_json::from_str(include_str!("../rewardflow/scope.json")).unwrap();
    assert_eq!(packet["rust"], scope["rust"]);
    packet["selected"].take()
}

fn main() {
    let args: Vec<_> = env::args().collect();
    if args.len() == 2 && args[1] == "1" {
        let reply = child(rmp_serde::from_read(io::stdin().lock()).unwrap());
        io::stdout()
            .write_all(&rmp_serde::to_vec(&reply).unwrap())
            .unwrap();
        return;
    }
    assert_eq!(args.len(), 3);
    let scope: Value = serde_json::from_str(include_str!("../rewardflow/scope.json")).unwrap();
    let cases = scope["rust"]["cases"].as_u64().unwrap() as usize;
    let mut proofs = String::from(
        "import LiveRewardFlow\nimport ResumeFlow\nnamespace RewardResume\nopen RewardFlow\n",
    );
    let mut corruptions = 0;
    let mut words = 0;
    let mut reports = vec![];
    for i in 0..cases {
        let row = capture(i, &args[2]);
        let incoming: Vec<Raw> = from_value(row[2].clone()).unwrap();
        let keys: Vec<Key> = from_value(row[4].clone()).unwrap();
        let before: Snapshot = from_value(row[5].clone()).unwrap();
        let prefix: Snapshot = from_value(row[6].clone()).unwrap();
        let log: Vec<Call> = from_value(row[7].clone()).unwrap();
        let mut hot = Journal::new(before[0], before[1]);
        assert_eq!(hot.snapshot(), before);
        let original = evidence(incoming[0]);
        assert_eq!(
            original.row,
            Evidence::new(before[0], before[1], original.paid[5]).row
        );
        let prior: Vec<_> = incoming
            .into_iter()
            .map(|e| hot.record(evidence(e)))
            .collect();
        assert_eq!(json!(prior), row[3]);
        assert_eq!(hot.snapshot(), prefix);
        let mut next = original;
        let [_, _, _, payer, recipient, gross, fee, net] = original.paid;
        let event = [7, payer, recipient, gross];
        let mut forecast = hot.book.clone();
        next.row = forecast.apply(event).unwrap();
        let mut distinct = next;
        distinct.review[1] = 5;
        distinct.review[2] = 11;
        distinct.paid[1] = 11;
        let mut wrong = distinct;
        wrong.paid[4] = 4;
        let mut later = next;
        later.row = forecast.apply(event).unwrap();
        let suffix = [original, next, wrong, distinct, later];
        let expected = suffix.map(|e| hot.record(e));
        assert_eq!(expected, [2, 2, 4, 0, 2]);
        let source = original.paid[0];
        let bytes = encode(source, &keys);
        assert_eq!(bytes.len(), 8 * (keys.len() + 1));
        let request = (
            source,
            keys,
            log,
            bytes,
            suffix.iter().map(|e| (e.review, e.paid, e.row)).collect(),
        );
        let (restored, after, lost, status, rejected, calls) = cold(&request);
        assert_eq!(restored, prefix);
        assert_eq!(status, expected);
        assert_eq!(after, hot.snapshot());
        assert_eq!(lost[0] + lost[1] + gross, restored[0] + restored[1]);
        assert_eq!(lost[2] + lost[3], restored[2] + restored[3] + net);
        assert_eq!(lost[8] + lost[9], restored[8] + restored[9] + fee);
        assert_eq!(&lost[..11], &after[..11]);
        assert_ne!(lost[11], after[11]);
        corruptions += rejected;
        words += request.3.len() / 8;
        let attempts = suffix.map(Evidence::lean).join(",");
        let events: Vec<_> = calls.iter().map(|x| x.1).collect();
        let rows: Vec<_> = calls.iter().map(|x| x.2).collect();
        writeln!(proofs,"def sample{i} : Sample := ⟨{:?},{},[{attempts}],{restored:?},{after:?},{lost:?},{status:?},visible {} {rows:?}⟩",request.3,next.lean(),fixture::events(&events)).unwrap();
        writeln!(proofs,"theorem resumed{i} : Verified packet c{i} sample{i} := verify compiledPacket.1 compiledPacket.2 (by decide +kernel)\nrun_cmd Rewards.audit [``resumed{i}]").unwrap();
        reports.push(json!([
            request.1, request.3, request.4, restored, after, lost, status, rejected, calls
        ]));
    }
    proofs.push_str("end RewardResume\n");
    if args[2] == "1" {
        std::fs::write(env::var_os("RESTART_CASES").unwrap(), proofs).unwrap()
    }
    let mut report = json!({"rust":{"processes":cases,"corruptions":corruptions,"counterexamples":reports.len(),"bytes":words*8,"suffix_events":cases*5}});
    if !args[1].is_empty() {
        report["selected"] = reports[args[1].parse::<usize>().unwrap()].clone()
    }
    println!("{report}");
}
