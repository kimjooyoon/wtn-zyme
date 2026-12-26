use super::*;
use anchor::Anchor;
#[path = "approved_check.rs"]
pub(crate) mod approved;
#[path = "current_check.rs"]
pub(crate) mod current;
#[path = "sequence_check.rs"]
pub(crate) mod sequence;
use std::{
    io::{BufRead, BufReader, Read},
    process::Child,
    sync::mpsc::{Receiver, channel},
    thread::{self, JoinHandle},
    time::Duration,
};

const SETUP: &[u8] = include_bytes!("../../../received.follow.cases.json");
const RULE: &[u8] = include_bytes!("../../../received.follow.json");
const IDLE: &str = "/usr/bin/true";

struct Peer {
    process: Child,
    queue: Receiver<Vec<u8>>,
    reader: Option<JoinHandle<()>>,
}

impl Drop for Peer {
    fn drop(&mut self) {
        if self.reader.is_some() {
            let _ = self.process.kill();
            let _ = self.process.wait();
        }
    }
}

impl Peer {
    fn launch(root: &Root, program: &Path, args: &[&str]) -> Child {
        Command::new("/bin/sh")
            .current_dir(&root.0)
            .env_clear()
            .env("PATH", env::var_os("PATH").unwrap())
            .env("HOME", &root.0)
            .env("TMPDIR", env::temp_dir())
            .env("LINES_CACHE", root.0.join("cache"))
            .env("LINES_KEYS", root.0.join("keys"))
            .args([
                "-ec",
                r#"exec 8<market.needs 9<market.deals; exec "$@""#,
                "0",
            ])
            .arg(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    }

    fn open(root: &Root, program: &Path, args: &[&str]) -> Self {
        let mut process = Self::launch(root, program, args);
        let mut output = BufReader::new(process.stdout.take().unwrap());
        let (tx, queue) = channel();
        let reader = thread::spawn(move || {
            loop {
                let mut line = Vec::new();
                match output.read_until(b'\n', &mut line) {
                    Ok(0) | Err(_) => break,
                    _ => {
                        if tx.send(line).is_err() {
                            break;
                        }
                    }
                }
            }
        });
        Self {
            process,
            queue,
            reader: Some(reader),
        }
    }

    fn send(&mut self, bytes: &[u8]) {
        let sink = self.process.stdin.as_mut().unwrap();
        sink.write_all(bytes).unwrap();
        sink.flush().unwrap();
    }

    fn exchange(&mut self, input: &[u8], count: usize) -> Vec<u8> {
        self.send(input);
        let mut bytes = Vec::new();
        for _ in 0..count {
            let line = self.queue.recv_timeout(Duration::from_secs(10)).unwrap();
            assert_eq!(line.last(), Some(&b'\n'));
            bytes.extend(line);
        }
        bytes
    }

    fn end(mut self, fault: Option<(u32, usize)>) {
        drop(self.process.stdin.take());
        let status = self.process.wait().unwrap();
        let mut errors = Vec::new();
        self.process
            .stderr
            .take()
            .unwrap()
            .read_to_end(&mut errors)
            .unwrap();
        self.reader.take().unwrap().join().unwrap();
        assert!(self.queue.try_recv().is_err());
        if let Some((code, at)) = fault {
            assert_eq!(status.code(), Some(1));
            assert_eq!(errors, format!("[-1,{code},{at}]\n").as_bytes());
        } else {
            assert!(status.success() && errors.is_empty());
        }
    }
}

fn writer(root: &Root) {
    for name in NAMES {
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(root.0.join(name))
            .unwrap();
        file.try_lock().unwrap();
        file.unlock().unwrap();
    }
}

fn pins(seed: &Seed) -> [[u8; 32]; 2] {
    seed.each_ref().map(|b| hash(b))
}

fn metadata(
    args: &Value,
    first: u64,
    revision: &str,
    kit: &Kit,
    count: usize,
) -> Vec<(u64, &'static str, Value)> {
    let mut plan = vec![(first, "receipts", args.clone())];
    for &k in &kit.order {
        if k < count {
            plan.push((first + plan.len() as u64, "read", json!({"id":kit.ids[k]})));
        }
    }
    plan.push((
        first + plan.len() as u64,
        "ledger_head",
        json!({"since":revision}),
    ));
    plan
}

fn identity(rpc: &[u8], frame: &[u8], reply: &[u8], seed: &Seed) -> Value {
    json!([
        deals::hash(rpc),
        deals::hash(frame),
        deals::hash(reply),
        deals::hash(&seed[1])
    ])
}

fn header() -> Vec<u8> {
    rpc(std::iter::empty())
}

struct Buyer<'a> {
    root: Root,
    oracle: Peer,
    agent: Peer,
    anchor: &'a Anchor,
    args: Value,
    kit: &'a Kit,
    first: u64,
    seen: Seed,
    pairs: Vec<Value>,
}

impl<'a> Buyer<'a> {
    fn open(market: &Market<'_>, kit: &'a Kit, saved: &'a Approval) -> Self {
        let root = Root::new(&kit.seed);
        let wt = &market.pinned.as_ref().unwrap().0;
        let mut oracle = Peer::open(
            &root,
            wt,
            &[
                ".",
                "mcp",
                "--market-fds",
                "8",
                "9",
                "--ledger-buyer",
                "mina",
                "0",
            ],
        );
        let hello = oracle.exchange(&header(), 1);
        assert_eq!(body(&hello), b"");
        let agent = Peer::open(&root, &market.lab.program, &["3", "2", "2"]);
        let mut args = saved.args.clone();
        args["ids"].as_array_mut().unwrap().reverse();
        Self {
            root,
            oracle,
            agent,
            args,
            first: 1,
            anchor: saved.anchor.as_ref().unwrap(),
            kit,
            seen: kit.seed.clone(),
            pairs: vec![],
        }
    }

    fn step(&mut self, action: Option<u8>, count: usize, settled: bool) {
        let seed = self.root.read();
        let changed = seed[1] != self.seen[1];
        let poll = action == Some(0);
        assert!(!changed || poll);
        assert_eq!(self.seen[0], seed[0]);
        assert!(seed[1].starts_with(&self.seen[1]));
        let first = self.first;
        let revision = deals::hash(&seed[1]);
        let mut plan = Vec::new();
        if poll {
            plan.push((
                first,
                "ledger_head",
                json!({"since":deals::hash(&self.seen[1])}),
            ));
        }
        if !poll || changed {
            plan.extend(metadata(
                &self.args,
                first + u64::from(poll),
                &revision,
                self.kit,
                count,
            ));
        }
        let n = plan.len();
        let raw = rpc(plan);
        let wtn = raw.strip_prefix(header().as_slice()).unwrap();
        let frame = if let Some(op) = action {
            self.anchor.follow(pins(&self.seen), op, first, 2).unwrap()
        } else {
            let order = (0..self.kit.ids.len() as u8).rev().collect::<Vec<_>>();
            self.anchor
                .frame(pins(&self.seen), first, 2, &order)
                .unwrap()
        };
        let expected = self.oracle.exchange(wtn, n);
        writer(&self.root);
        assert_eq!(self.root.read(), seed);
        let received = self.agent.exchange(&frame, n);
        writer(&self.root);
        assert_eq!(self.root.read(), seed);
        assert_eq!(received, expected);
        let mut records = lines(&received).into_iter();
        if poll {
            let result = checked(records.next().unwrap());
            if changed {
                assert_eq!(
                    result,
                    json!({"unchanged":false,"day":0,"revision":revision})
                );
            } else {
                assert_eq!(result, json!({"unchanged":true}));
            }
        }
        if changed || !poll {
            let page = checked(records.next().unwrap());
            assert_eq!(page["revision"], revision);
            assert_eq!(
                page["purchase"]["payment"],
                if settled { "paid" } else { "not_paid" }
            );
            assert_eq!(page["purchase"]["retry_payment"], false);
            for (i, &k) in self.kit.order.iter().rev().enumerate() {
                let slot = &page["positions"][i];
                if k >= count {
                    assert_eq!(slot, "offered");
                } else if settled {
                    assert!(slot.is_number());
                }
            }
            for &k in &self.kit.order {
                if k < count {
                    assert_eq!(
                        checked(records.next().unwrap())["value"],
                        self.kit.samples[k]
                    );
                }
            }
            assert_eq!(checked(records.next().unwrap()), json!({"unchanged":true}));
        }
        assert!(records.next().is_none());
        self.pairs.push(identity(wtn, &frame, &expected, &seed));
        self.first += n as u64;
        self.seen = seed;
    }
}

fn lifecycle(
    market: &Market<'_>,
    kit: &Kit,
    saved: &Approval,
    cases: &Cases,
) -> (Seed, Vec<Value>, u64) {
    let wt = &market.pinned.as_ref().unwrap().0;
    let mut live = Buyer::open(market, kit, saved);
    live.step(None, 0, false);
    live.step(Some(0), 0, false);
    for (i, (id, text)) in kit.ids.iter().zip(&kit.samples).enumerate() {
        let outcome =
            checked(
                live.root
                    .mcp(wt, "--as", "mill", "give", json!({"id":id,"text":text})),
            );
        assert!(outcome["receipt"].is_string());
        if [2, 5, kit.ids.len()].contains(&(i + 1)) {
            live.step(Some(0), i + 1, false);
            live.step(Some(1), i + 1, false);
        }
    }
    for &index in &cases.judged {
        live.root
            .add(wt, &format!("accept {} mina", kit.ids[index]));
    }
    let n = kit.ids.len();
    live.step(Some(0), n, true);
    live.step(Some(0), n, true);
    live.step(Some(1), n, true);
    live.agent.end(None);
    live.oracle.end(None);
    assert_eq!(live.root.read(), live.seen);
    writer(&live.root);
    (live.seen, live.pairs, live.first - 1)
}

fn refusal(market: &Market<'_>, seed: &Seed, anchor: &Anchor) -> usize {
    let open = anchor.frame(pins(seed), 1, 0, &[]).unwrap();
    let next = anchor.follow(pins(seed), 0, 2, 0).unwrap();
    let mut count = 0;
    let mut deny = |mut frame: Vec<u8>, change: u8, fault: (u32, usize)| {
        let root = Root::new(seed);
        let mut session = Peer::open(&root, &market.lab.program, &["3", "2", "2"]);
        let row = checked(lines(&session.exchange(&open, 1)).remove(0));
        assert_eq!(row["purchase"]["payment"], "paid");
        writer(&root);
        match change {
            0 => (),
            1 => {
                let mut drift = seed[1].clone();
                drift[0] = b'x';
                fs::write(root.0.join(NAMES[1]), drift).unwrap();
            }
            2 => fs::write(root.0.join(NAMES[1]), &seed[1][..3]).unwrap(),
            3 => fs::write(root.0.join(NAMES[0]), &b" "[..]).unwrap(),
            4 => {
                let path = root.0.join(NAMES[1]);
                fs::remove_file(&path).unwrap();
                fs::OpenOptions::new()
                    .mode(0o600)
                    .create_new(true)
                    .write(true)
                    .open(path)
                    .unwrap()
                    .write_all(&seed[1])
                    .unwrap();
            }
            5 => {
                root.add(&market.pinned.as_ref().unwrap().0, "deposit mina 1");
                frame[110] = 1;
            }
            _ => unreachable!(),
        }
        let before = root.read();
        session.send(&frame);
        session.end(Some(fault));
        assert_eq!(root.read(), before);
        writer(&root);
        count += 1;
    };
    for (pos, err) in [
        (12, (31, 2)),
        (44, (31, 0)),
        (76, (31, 1)),
        (108, (27, 0)),
        (110, (26, 0)),
        (119, (26, 0)),
        (120, (31, 5)),
    ] {
        let mut broken = next.clone();
        broken[pos] ^= 8;
        deny(broken, 0, err);
    }
    for cut in [1, 3, 4, 10, 151] {
        deny(next[..cut].to_vec(), 0, (27, 0));
    }
    deny(65533u32.to_le_bytes().to_vec(), 0, (4, 0));
    deny(open.clone(), 0, (27, 0));
    for (change, err) in [
        (1, (31, 1)),
        (2, (31, 1)),
        (3, (31, 0)),
        (4, (31, 3)),
        (5, (31, 1)),
    ] {
        deny(next.clone(), change, err);
    }
    let root = Root::new(seed);
    let mut wrong = Peer::open(&root, &market.lab.program, &["3", "4", "2"]);
    let first = checked(lines(&wrong.exchange(&open, 1)).remove(0));
    assert_eq!(first["purchase"]["reason"], "wrong_terms");
    assert_eq!(first["purchase"]["payment"], "unknown");
    wrong.send(&next);
    wrong.end(Some((18, 0)));
    let mut overflow = Peer::open(&root, &market.lab.program, &["3", "2", "2"]);
    assert_eq!(lines(&overflow.exchange(&open, 1)).len(), 1);
    let expected = overflow.exchange(&next, 1);
    for _ in 2..256 {
        assert_eq!(overflow.exchange(&next, 1), expected);
    }
    overflow.send(&next);
    overflow.end(Some((4, 256)));
    writer(&root);
    assert_eq!(root.read(), *seed);
    count + 2
}

fn above_idle(rss: &[[u64; 3]], idle: &[[u64; 3]]) -> bool {
    assert_eq!(rss.len(), idle.len());
    assert!(!rss.is_empty());
    let bound = idle.iter().map(|r| r[1].max(r[2])).max().unwrap();
    rss.iter().all(|r| r[1].min(r[2]) > bound)
}

#[cfg(test)]
#[test]
fn peak_separation() {
    let idle = [[0, 15, 16], [1, 17, 12], [0, 14, 13]];
    let mut samples = [[0, 20, 21], [1, 18, 22], [0, 30, 31]];
    assert!(above_idle(&samples, &idle));
    assert!(!above_idle(&idle, &idle));
    samples[0][1] = 17;
    assert!(!above_idle(&samples, &idle));
    samples[0] = [0, 20, 16];
    assert!(!above_idle(&samples, &idle));
}

fn repeat(
    market: &Market<'_>,
    seed: &Seed,
    kit: &Kit,
    saved: &Approval,
    bench: &Value,
    packed: bool,
) -> (Value, Value) {
    let [orders, frames, action]: [usize; 3] = serde_json::from_value(bench.clone()).unwrap();
    assert_eq!(orders, kit.ids.len());
    let anchor = saved.anchor.as_ref().unwrap();
    let mut plan = Vec::new();
    let versions = pins(seed);
    let revision = deals::hash(&seed[1]);
    let mut wire = if packed {
        anchor
            .sequence(
                versions,
                1,
                2,
                &[],
                [
                    u8::try_from(frames - 1).unwrap(),
                    action.try_into().unwrap(),
                ],
            )
            .unwrap()
    } else {
        Vec::new()
    };
    let mut rows = Vec::new();
    for turn in 0..frames {
        let first = plan.len() as u64 + 1;
        if !packed {
            wire.extend(if turn == 0 {
                anchor.frame(versions, first, 2, &[]).unwrap()
            } else {
                anchor.follow(versions, action as u8, first, 2).unwrap()
            });
        }
        let commands = if turn == 0 || action == 1 {
            metadata(&saved.args, first, &revision, kit, orders)
        } else {
            vec![(first, "ledger_head", json!({"since":revision}))]
        };
        rows.push((commands.len(), first));
        plan.extend(commands);
    }
    let calls = plan.len();
    let request = rpc(plan);
    let root = Root::new(seed);
    let original = limited(market, &root, 0, "mina", &request);
    let expected = body(&original);
    assert_eq!(root.read(), *seed);
    let mut records = lines(expected).into_iter();
    for (n, id) in rows {
        if n > 1 {
            let receipt = records.next().unwrap();
            assert_eq!(receipt["id"], id);
            let page = checked(receipt);
            assert_eq!(page["revision"], revision);
            assert_eq!(page["purchase"]["payment"], "paid");
            assert_eq!(page["purchase"]["retry_payment"], false);
            for &k in &kit.order {
                assert_eq!(checked(records.next().unwrap())["value"], kit.samples[k]);
            }
        }
        assert_eq!(checked(records.next().unwrap()), json!({"unchanged":true}));
    }
    assert!(records.next().is_none());
    let channel = ["3", "2", if packed { "3" } else { "2" }];
    let setups = [
        (
            market.pinned.as_ref().unwrap().0.as_path(),
            &[
                ".",
                "mcp",
                "--market-fds",
                "8",
                "9",
                "--ledger-buyer",
                "mina",
                "0",
            ][..],
            request.as_slice(),
        ),
        (
            market.lab.program.as_path(),
            channel.as_slice(),
            wire.as_slice(),
        ),
    ];
    let cost_check::Series {
        medians: [ns, rss],
        samples,
        idle,
    } = cost_check::series(
        market,
        seed,
        setups,
        expected,
        Some((&original, Path::new(IDLE))),
    );
    let resolved = above_idle(&samples[1], &idle);
    let [speed, memory, rate]: [u64; 3] =
        serde_json::from_value(market.lab.cases["clock"]["goal"].clone()).unwrap();
    let input = request.len() - header().len();
    let requests = if packed { 1 } else { frames };
    let met = [
        ns[0] / ns[1] >= speed,
        resolved && rss[0] / rss[1] >= memory,
        calls / requests >= rate as usize,
        input / wire.len() >= rate as usize,
    ];
    let pair = identity(&request, &wire, expected, seed);
    let size = [calls, requests, input, wire.len(), expected.len()];
    let stats = json!({"ns":ns,"rss":rss,"samples":samples,"idle":idle,"above_idle":resolved,"size":size,"met":met,"pair":pair,"raw":deals::hash(&original)});
    (json!([pair, size]), stats)
}

pub(crate) fn verify(market: &Market<'_>) -> Value {
    let cfg: Value = serde_json::from_slice(SETUP).unwrap();
    assert_eq!(cfg["control"]["exe"], IDLE);
    let base: Value = serde_json::from_slice(CONFIG).unwrap();
    let cases: Cases = serde_json::from_slice(CASES).unwrap();
    let mut saved = Approval::default();
    let kit = cases.purchase(market, Some(&mut saved));
    let (seed, pairs, calls) = lifecycle(market, &kit, &saved, &cases);
    let faults = refusal(market, &seed, saved.anchor.as_ref().unwrap());
    let (mut comparisons, mut metrics) = (Vec::new(), Vec::new());
    for scenario in cfg["bench"].as_array().unwrap() {
        let (pair, stats) = repeat(market, &seed, &kit, &saved, scenario, false);
        comparisons.push(pair);
        metrics.push(stats);
    }
    let aggregate = json!({"calls":calls,"frames":pairs.len(),"faults":faults,"sha256":deals::hash(&serde_json::to_vec(&pairs).unwrap()),
        "series":deals::hash(&serde_json::to_vec(&comparisons).unwrap())});
    assert_eq!(aggregate, cfg["expected"]);
    assert_eq!(
        cfg["raw"],
        json!(metrics.iter().map(|m| &m["raw"]).collect::<Vec<_>>())
    );
    assert_eq!(json!(pairs), cfg["pairs"]);
    json!({"checks":aggregate,"metrics":metrics,"source":base["source"],"policy":deals::hash(RULE)})
}
