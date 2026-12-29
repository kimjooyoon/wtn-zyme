use super::*;
use serde_json::Value;
use wtn_zyme::book::fused::snapshot::stage;

const SEED: &[u8] = b"deposit p 200\noffer c7 p 50\noffer c3 p 20\ncancel c3 p\n";
const DELTA: &[u8] = b"deposit p 30\nday\n";

struct Trial {
    args: Vec<String>,
    wire: Vec<u8>,
    prefix: Vec<u8>,
    frame: Vec<u8>,
    plan: Value,
    quote: usize,
    history: usize,
}

impl Trial {
    fn new(ids: &str, start: usize) -> Self {
        let text = format!("phase_counts {ids}\nphases {ids}\nphase_runs {ids}\n");
        let (mut args, frame, _) = windows::prepare(142, SEED, json!(text));
        args[6] = "7".into();
        let src = json!([2, [[0, 1, [112]], [1, 0], [5, 1, [0, 1]], [5, 17, []]]]);
        let mut a = Agent::open(None).unwrap();
        let key = a.request(&json!([45, src])).unwrap()[1].clone();
        let mut q = json!([64, 143, args[0], key, src, [30], text, start, args[2], 0]);
        let quote = a.request(&q).unwrap();
        let plan = a
            .request(&json!([64, 120, quote[3][2], [142, text], 8192]))
            .unwrap();
        args.push(plan[2].as_str().unwrap().into());
        let read = hex::decode(plan[4].as_str().unwrap()).unwrap();
        let grant = json!([120, args[11], read.len()]);
        let ack = json!([
            142,
            args[1],
            frame.len(),
            args[11],
            hex::encode(Sha256::digest(&read))
        ]);
        q[6] = json!(text.len());
        let wire = format!("{q}\n{text}{grant}\n{ack}\n").into_bytes();
        let head = format!("{quote}\n");
        let prefix = [head.as_bytes(), &read, &frame].concat();
        let mut compiled = vec![];
        stage::serve(&wire[..], &mut compiled).unwrap();
        assert_eq!(compiled, prefix);
        Self {
            args,
            wire,
            prefix,
            frame,
            plan,
            quote: head.len(),
            history: head.len() + read.len(),
        }
    }
    fn run(&self, root: &Path, out: impl Write) -> R<bool> {
        Host::commit_session(root, &self.args, &self.wire[..], out)
    }
    fn split(&self) -> Vec<u8> {
        let d = Scratch::new();
        fs::write(d.0.join("market.deals"), SEED).unwrap();
        let mut reply = self.prefix.clone();
        assert_eq!(
            Host::commit_snapshot(&d.0, &self.args[..11], &self.frame[..], &mut reply),
            Ok(true)
        );
        assert_eq!(
            fs::read(d.0.join("market.deals")).unwrap(),
            [SEED, DELTA].concat()
        );
        reply
    }
}
struct Sink {
    fail: usize,
    count: usize,
    cap: usize,
}
impl Write for Sink {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.cap.min(buf.len());
        self.cap -= n;
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.count += 1;
        if self.count == self.fail {
            Err(std::io::ErrorKind::BrokenPipe.into())
        } else {
            Ok(())
        }
    }
}
#[test]
fn session_exact_transcript_and_recovery_after_every_output_barrier() {
    for ids in ["c7 c3 c3 c0", "c7 c6 c5 c4 c3 c2 c1 c0"] {
        let case = Trial::new(ids, SEED.len());
        let expected = case.split();
        for (fail, cap) in [
            (1, usize::MAX),
            (2, usize::MAX),
            (3, usize::MAX),
            (0, 0),
            (0, case.quote),
            (0, case.history),
            (0, case.prefix.len() - 1),
        ] {
            let d = Scratch::new();
            let file = d.0.join("market.deals");
            fs::write(&file, SEED).unwrap();
            assert_eq!(
                case.run(
                    &d.0,
                    Sink {
                        fail,
                        count: 0,
                        cap
                    }
                )
                .unwrap_err()
                .0,
                11
            );
            assert_eq!(fs::read(&file).unwrap(), SEED);
        }
        for (fail, cap) in [
            (4, usize::MAX),
            (0, case.prefix.len()),
            (0, expected.len() - 1),
        ] {
            let d = Scratch::new();
            let file = d.0.join("market.deals");
            fs::write(&file, SEED).unwrap();
            assert_eq!(
                case.run(
                    &d.0,
                    Sink {
                        fail,
                        count: 0,
                        cap
                    }
                ),
                Err((21, 0))
            );
            let cut = [SEED, DELTA].concat();
            assert_eq!(fs::read(&file).unwrap(), cut);
            let later = [&cut[..], b"day\n"].concat();
            fs::write(&file, &later).unwrap();
            let (args, wire) = resume::recover(&case.plan, &later, 4096);
            let recovered = resume::read(&d.0, &args, &wire).unwrap();
            assert_eq!(
                &expected[case.prefix.len()..],
                [b"{\"added\":2}\n".as_slice(), &recovered].concat()
            );
        }
        for capacity in [1, 7, 8192] {
            let d = Scratch::new();
            let file = d.0.join("market.deals");
            fs::write(&file, SEED).unwrap();
            let mut reply = Vec::new();
            let input = BufReader::with_capacity(capacity, &case.wire[..]);
            assert_eq!(
                Host::commit_session(&d.0, &case.args, input, &mut reply),
                Ok(true)
            );
            assert_eq!(reply, expected);
            assert_eq!(fs::read(file).unwrap(), [SEED, DELTA].concat());
        }
    }
}

#[test]
fn session_each_host_bound_and_eof_precedes_ledger_access() {
    let d = Scratch::new();
    let file = d.0.join("market.deals");
    fs::write(&file, SEED).unwrap();
    let t = Trial::new("c7 c3 c3 c0", SEED.len());
    for i in 0..t.wire.len() {
        let mut out = Vec::new();
        assert!(
            Host::commit_session(&d.0, &t.args, &t.wire[..i], &mut out).is_err(),
            "{i}"
        );
        assert!(t.prefix.starts_with(&out));
    }
    for i in [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11] {
        let mut bad = t.args.clone();
        bad[i] = match i {
            0..=2 | 11 => "01".repeat(32),
            3..=6 => "1".into(),
            7 => "1".into(),
            8 => "6".into(),
            _ => (bad[i].parse::<usize>().unwrap() - 1).to_string(),
        };
        let mut out = Vec::new();
        assert!(
            Host::commit_session(&d.0, &bad, &t.wire[..], &mut out).is_err(),
            "{i}"
        );
        assert!(t.prefix.starts_with(&out));
        if i == 11 {
            assert!(out.is_empty());
        }
    }
    let mut extra = t.wire.clone();
    extra.push(10);
    assert_eq!(
        Host::commit_session(&d.0, &t.args, &extra[..], Vec::new()),
        Err((25, 2))
    );
    let mut bad = t.wire.clone();
    let p = bad.len() - 4;
    bad[p] = if bad[p] == b'1' { b'0' } else { b'1' };
    assert_eq!(
        Host::commit_session(&d.0, &t.args, &bad[..], Vec::new()),
        Err((31, 2))
    );
    for at in [0, SEED.len() - 1, SEED.len() + 1] {
        let shifted = Trial::new("c7 c3 c3 c0", at);
        assert_eq!(shifted.run(&d.0, Vec::new()), Err((19, 0)));
    }
    assert_eq!(fs::read(&file).unwrap(), SEED);
}

#[test]
fn session_competes_with_the_old_host_at_the_same_revision() {
    let t = Trial::new("c7 c3 c3 c0", SEED.len());
    let expected = t.split();
    for old in [false, true] {
        let d = Scratch::new();
        let file = d.0.join("market.deals");
        fs::write(&file, SEED).unwrap();
        let barrier = std::sync::Barrier::new(2);
        let attempt = |split| {
            let mut out = vec![];
            barrier.wait();
            let res = if split {
                out.extend_from_slice(&t.prefix);
                Host::commit_snapshot(&d.0, &t.args[..11], &t.frame[..], &mut out)
            } else {
                t.run(&d.0, &mut out)
            };
            (res, out)
        };
        let (a, b) = std::thread::scope(|s| {
            let child = s.spawn(|| attempt(old));
            (attempt(false), child.join().unwrap())
        });
        let (win, lose) = if a.0 == Ok(true) { (a, b) } else { (b, a) };
        assert_eq!(win.0, Ok(true));
        assert_eq!(win.1, expected);
        assert_eq!(lose.0, Err((19, 0)));
        assert_eq!(lose.1, t.prefix);
        assert_eq!(fs::read(&file).unwrap(), [SEED, DELTA].concat());
    }
}
