mod compare;
pub(super) mod profile;
mod session;
use compare::{Flow, compare, measure};
mod draft;
mod market;
mod selection;
use super::{Channel, host::*, joined::bind, judge::sha};
use serde_json::{Value, json};
use std::{
    fmt::Write as _,
    fs,
    io::Write as _,
    path::Path,
    process::{Command, Stdio},
};

const BIN: &str = "wtn-zyme-claim";
const QUESTIONS: &[u8] = b"balance a2\nbalance a1\nbalance a2 c9\n";
type Grant = [u64; 10];

struct Plan {
    mode: u64,
    questions: &'static [u8],
    request: Value,
    frame: Vec<u8>,
    grant: Grant,
    tag: String,
    rev: String,
    writes: Vec<u8>,
}

impl Plan {
    fn new(c: &mut Channel, initial: &[u8], count: usize, bond: u64) -> Self {
        let rev = sha(initial);
        let events = json!([3, count, [], [[8, 2, [0, 1], bond]]]);
        let reads = json!([2, 3, [[2], [1], [2, 9]]]);
        let request = json!([64, 80, rev, events, reads]);
        let mut text = String::new();
        for i in 0..count {
            writeln!(text, "claim c{i} a2").unwrap();
        }
        let writes = text.into_bytes();
        let frame = serde_json::to_vec(&[events.clone(), reads.clone()]).unwrap();
        let size = (frame.len() as u32).to_le_bytes();
        let tag = bind(
            80,
            &rev,
            &[size.as_slice(), &frame, &writes, QUESTIONS].concat(),
        );
        let grant = [
            257,
            1,
            2,
            0,
            count as u64 - 1,
            0,
            0,
            count as u64 * bond,
            bond,
            count as u64,
        ];
        let header = json!([80, 3, rev, tag]);
        let sizes = json!([
            count,
            grant[7],
            3,
            writes.len(),
            writes.len() + QUESTIONS.len()
        ]);
        assert_eq!(
            c.call(&request),
            json!([64, header, sizes, std::str::from_utf8(&frame).unwrap()])
        );
        let preview = c.call(&json!([64, 81, rev, events, reads, grant]));
        assert_eq!(preview, json!([64, header, sizes, grant, 0]));
        Self {
            mode: 80,
            questions: QUESTIONS,
            request,
            frame,
            grant,
            tag,
            rev,
            writes,
        }
    }
    fn command(&self, root: &Path, mode: u64, grant: Grant, tag: &str) -> Command {
        let mut cmd = local(root, BIN);
        cmd.arg(mode.to_string())
            .arg(root)
            .arg(&self.rev)
            .arg(tag)
            .args(grant.map(|v| v.to_string()));
        cmd
    }
    fn submit(&self, root: &Path) -> Command {
        self.command(root, self.mode, self.grant, &self.tag)
    }
}

fn seed(n: usize) -> Vec<u8> {
    let mut text = format!("deposit a1 {}\ndeposit a2 {}\n", 10 * n, 40 * n + 5);
    for i in 0..n {
        writeln!(text, "offer c{i} a1 10").unwrap();
    }
    let stage = Stage::new();
    let root = stage.dir("initial");
    add(&root, text.as_bytes());
    let b = history(&root);
    check_bytes(&b, text.as_bytes());
    b
}

fn install(root: &Path, data: &[u8]) {
    fs::write(root.join("market.deals"), data).unwrap();
}

fn reject(root: &Path, mut cmd: Command, input: &[u8], code: i32) {
    let before = fs::read(root.join("market.deals")).ok();
    let out = pipe(&mut cmd, input);
    assert!(!out.status.success() && out.stdout.is_empty());
    let fault = decode(&out.stderr);
    assert_eq!(fault[0], -1);
    assert_eq!(fault[1], code, "{fault}");
    assert_eq!(before, fs::read(root.join("market.deals")).ok());
}

fn controls(c: &mut Channel) -> Value {
    let stage = Stage::new();
    let root = stage.dir("control");
    let data = seed(2);
    let p = Plan::new(c, &data, 2, 40);
    reject(&root, p.submit(&root), &p.frame, 11);
    install(&root, &data);
    for (field, value) in [
        (0, 1),
        (0, 256),
        (1, 2),
        (2, 1),
        (3, 1),
        (4, 0),
        (7, 79),
        (8, 39),
        (9, 1),
    ] {
        let mut grant = p.grant;
        grant[field] = value;
        reject(&root, p.command(&root, 80, grant, &p.tag), &p.frame, 18);
    }
    reject(&root, p.command(&root, 78, p.grant, &p.tag), &p.frame, 27);
    reject(&root, p.command(&root, 80, p.grant, &p.rev), &p.frame, 31);
    reject(
        &root,
        p.submit(&root),
        &[p.frame.as_slice(), b"\n"].concat(),
        27,
    );
    reject(&root, p.submit(&root), &vec![b' '; 65537], 4);
    let low = Plan::new(c, &data, 2, 36);
    reject(&root, low.submit(&root), &low.frame, 7);
    let mut failures = Vec::new();
    for (case, tail) in [
        "offer c1 a1 10\n",
        "offer c1 a2 10\n",
        "offer c1 a1 11\n",
        "offer c1 a1 10 a2\n",
        &format!("offer c1 a1 10 sha256-{}\n", "a".repeat(64)),
        "offer c1 a1 10\ncancel c1 a1\n",
        "",
    ]
    .into_iter()
    .enumerate()
    {
        let balance = if case == 0 { 79 } else { 100 };
        let body = format!("deposit a1 100\ndeposit a2 {balance}\noffer c0 a1 10\n{tail}");
        let tx = Plan::new(c, body.as_bytes(), 2, 40);
        install(&root, body.as_bytes());
        reject(&root, tx.submit(&root), &tx.frame, 7);
        let native = pipe(&mut wtn(&root, "add"), &tx.writes);
        if matches!(case, 2 | 3) {
            assert!(native.status.success(), "{:?}", native.stderr);
            check_bytes(&history(&root), &[body.as_bytes(), &tx.writes].concat());
        } else {
            assert!(!native.status.success());
            check_bytes(&history(&root), body.as_bytes());
        }
        failures.push(tx.rev);
    }
    install(&root, &data);
    let (first, second) = std::thread::scope(|s| {
        let other = s.spawn(|| pipe(&mut p.submit(&root), &p.frame));
        let result = pipe(&mut p.submit(&root), &p.frame);
        (result, other.join().unwrap())
    });
    let (win, lost) = if first.status.success() {
        (first, second)
    } else {
        (second, first)
    };
    assert!(win.status.success() && !lost.status.success());
    assert_eq!(decode(&lost.stderr), json!([-1, 19, 0]));
    let after = [data.as_slice(), &p.writes].concat();
    check_bytes(&history(&root), &after);
    reject(&root, p.submit(&root), &p.frame, 19);
    let pipe_dir = stage.dir("lost");
    install(&pipe_dir, &data);
    let mut proc = p
        .submit(&pipe_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(proc.stdout.take());
    proc.stdin.take().unwrap().write_all(&p.frame).unwrap();
    let result = proc.wait_with_output().unwrap();
    assert!(!result.status.success());
    assert_eq!(decode(&result.stderr)[1], 21);
    check_bytes(&history(&pipe_dir), &after);
    json!({"scope":9,"stale":19,"winner":1,"uncertain":21,"unchanged":failures,"narrower":[2,3],"committed":sha(&after)})
}

pub(super) fn run(c: &mut Channel) -> Value {
    let stage = Stage::new();
    let dir = stage.dir("bin");
    let binary = [wtn(&dir, "add"), local(&dir, BIN)].map(|cmd| {
        let bytes = fs::read(cmd.get_program()).unwrap();
        json!([bytes.len(), sha(&bytes)])
    });
    let mut tests = controls(c);
    tests["draft"] = draft::check(c);
    let mut rows = [1, 4096].map(|n| compare(c, n, &json!(binary))).to_vec();
    let (initial, p, proof) = selection::check(c);
    tests["selection"] = proof;
    tests["direct"] = selection::direct(&initial, &p);
    let verifier = fs::read(zyme().get_program()).unwrap();
    rows.push(measure(c, &initial, &p, &json!(binary), Flow::Prepared));
    rows.push(measure(
        c,
        &initial,
        &p,
        &json!(binary),
        Flow::Separate(json!([verifier.len(), sha(&verifier)])),
    ));
    rows.push(measure(c, &initial, &p, &json!(binary), Flow::Direct));
    let (initial, mut p, search, controls) = market::check(c);
    tests["market"] = controls;
    rows.push(measure(
        c,
        &initial,
        &p,
        &json!(binary),
        Flow::Market(search.clone()),
    ));
    p.request[1] = json!(95);
    let (ack, controls) = session::check(c, &initial, &p);
    tests["session"] = controls;
    rows.push(measure(
        c,
        &initial,
        &p,
        &json!(binary),
        Flow::Session(search.clone(), ack.clone()),
    ));
    let preference = compare::preference(c, &rows, &initial, &p, &search, &ack);
    json!({"preference":preference,"v":1,"graph":[676,677,678,679],"binary":binary,"tests":tests,"rows":rows,
        "scope":"WTN_add_snapshot_fresh_ledger_warm_fs","samples":[2,20,5],"processes":[2,1],
        "fields":["p50_ns","p95_ns","peak_rss_B","exe_B"],"dispatch":false,"retry":false})
}
