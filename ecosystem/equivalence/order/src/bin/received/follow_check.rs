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

include!("follow_check/lifecycle.rs");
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
