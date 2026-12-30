use super::*;
use std::io::Write;
use wtn_zyme::book::{effects::forecast::RECORD_BYTES, fused::history::sequence::Sequence};

fn hash(v: &[u8]) -> String {
    hex::encode(Sha256::digest(v))
}

fn permit(args: &[String], input: &[u8], rows: &[u8]) -> Vec<String> {
    let plan = Sequence::read(&args[0], &args[1], &args[3], input).unwrap();
    let v = plan.order_quote(&hash(rows)).unwrap();
    assert_eq!(v[8], false);
    assert_eq!(
        v[3],
        hash(&input[v[5].as_u64().unwrap() as usize..plan.data().len()])
    );
    let mut grant = vec![
        v[2].as_str().unwrap().to_owned(),
        v[3].as_str().unwrap().to_owned(),
    ];
    grant.extend_from_slice(args);
    grant
}

fn initialize(seed: &[u8]) -> (Scratch, PathBuf) {
    let d = Scratch::new();
    let f = d.0.join("market.deals");
    fs::write(&f, seed).unwrap();
    (d, f)
}

pub(super) fn invalid(args: &[String], input: &[u8]) {
    let (d, f) = initialize(b"");
    let grant = permit(args, input, &[0; RECORD_BYTES * 2]);
    let mut out = Vec::new();
    assert!(Host::commit_order(&d.0, &grant, input, &mut out).is_err());
    assert!(out.is_empty());
    assert_eq!(fs::read(f).unwrap(), b"");
}

pub(super) fn mixed(args: &[String], input: &[u8], records: &[u8], ledger: &[u8]) {
    let seed = b"deposit p 100\noffer c7 p 30\n";
    let grant = permit(args, input, records);
    let (d, f) = initialize(seed);
    let mut out = Vec::new();
    assert_eq!(Host::commit_order(&d.0, &grant, input, &mut out), Ok(true));
    let mut rest = out.as_slice();
    let (entries, tail) = records.as_chunks::<RECORD_BYTES>();
    assert!(tail.is_empty());
    for row in entries {
        let size = u32::from_le_bytes(row[99..103].try_into().unwrap()) as usize;
        let (reply, tail) = rest.split_at(size);
        assert_eq!(Sha256::digest(reply).as_slice(), &row[103..]);
        rest = tail;
    }
    assert!(rest.is_empty());
    assert_eq!(fs::read(f).unwrap(), ledger);
}

struct Trial {
    words: Vec<String>,
    input: Vec<u8>,
    ledger: Vec<u8>,
    records: Vec<u8>,
    ends: [usize; 4],
}

impl Trial {
    fn new() -> Self {
        let mut ledger = b"deposit p 19\n".to_vec();
        let mut ends = [ledger.len(), 0, 0, 0];
        let mut tickets = vec![];
        for (i, amount) in [7, 9, 15].into_iter().enumerate() {
            tickets.push(recovery::build(&ledger, amount).2);
            ledger.extend(format!("deposit p {amount}\nday\n").as_bytes());
            ends[i + 1] = ledger.len();
        }
        let (mut args, input) = sequence::pack(&ledger, tickets);
        let s = Sequence::read(&args[0], &args[1], &args[3], &input[..]).unwrap();
        let q = s.quote().unwrap();
        args.push("8192".into());
        args.extend(
            q.as_array().unwrap()[6..12]
                .iter()
                .map(serde_json::Value::to_string),
        );
        let mut records = Vec::new();
        Host::forecast_chain(&args[0], &args[1..], &input[..], &mut records).unwrap();
        let words = permit(&args, &input, &records);
        Self {
            words,
            input,
            ledger,
            records,
            ends,
        }
    }
    fn before(&self, k: usize) -> &[u8] {
        &self.ledger[..self.ends[k]]
    }
    fn run(&self, d: &Scratch, out: impl Write) -> R<bool> {
        Host::commit_order(&d.0, &self.words, &self.input[..], out)
    }
}

#[test]
fn complete_validation_before_first_submission() {
    let t = Trial::new();
    let (d, f) = initialize(t.before(0));
    let reject = |words: &[String], data: &[u8]| {
        let mut out = Vec::new();
        assert!(Host::commit_order(&d.0, words, data, &mut out).is_err());
        assert!(out.is_empty());
        assert_eq!(fs::read(&f).unwrap(), t.before(0));
    };
    reject(&t.words[2..], &t.input);
    for (i, bad) in [
        (0, t.words[3].clone()),
        (0, hash(&t.records)),
        (1, hash(t.before(0))),
        (2, "2".into()),
        (3, hash(&[])),
        (4, hash(&[])),
        (5, "1".into()),
        (6, "1".into()),
        (7, "2".into()),
        (8, "5".into()),
        (9, "7".into()),
        (10, "8".into()),
        (11, "7".into()),
        (12, "1".into()),
    ] {
        let mut args = t.words.clone();
        args[i] = bad;
        reject(&args, &t.input);
    }
    for index in [0, t.ends[3] - 6, t.ends[3], t.input.len() - 1] {
        let mut bytes = t.input.clone();
        bytes[index] ^= 1;
        reject(&t.words, &bytes);
    }
    reject(&t.words, &[&t.input[..], b"\n"].concat());
    for index in [3, 35, 67, 99, 103, t.records.len() - 1] {
        let mut rows = t.records.clone();
        rows[index] ^= 1;
        reject(&permit(&t.words[2..], &t.input, &rows), &t.input);
    }
    fs::write(&f, b"deposit p 18\n").unwrap();
    let mut out = Vec::new();
    assert!(t.run(&d, &mut out).is_err());
    assert!(out.is_empty());
    assert_eq!(fs::read(&f).unwrap(), b"deposit p 18\n");
}

#[test]
fn any_lost_reply_stops_successors_and_refuses_repeat() {
    let t = Trial::new();
    let mut sent = 0;
    let (entries, tail) = t.records.as_chunks::<RECORD_BYTES>();
    assert!(tail.is_empty());
    for (i, row) in entries.iter().enumerate() {
        let len = u32::from_le_bytes(row[99..103].try_into().unwrap()) as usize;
        for limit in [sent, sent + 1, sent + len - 1] {
            let (d, f) = initialize(t.before(0));
            let mut buf = vec![0; limit];
            let mut pipe = &mut buf[..];
            assert_eq!(t.run(&d, &mut pipe), Err((21, i)));
            assert!(pipe.is_empty());
            assert_eq!(fs::read(&f).unwrap(), t.before(i + 1));
            let mut out = Vec::new();
            assert!(t.run(&d, &mut out).is_err());
            assert!(out.is_empty());
            assert_eq!(fs::read(f).unwrap(), t.before(i + 1));
        }
        sent += len;
    }
}

struct Between<F>(F);
impl<F: FnMut() -> std::io::Result<()>> Write for Between<F> {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        Ok(data.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        (self.0)()
    }
}

#[test]
fn flush_failure_or_changed_file_blocks_next_write() {
    let t = Trial::new();
    for case in 0..4 {
        let (d, f) = initialize(t.before(0));
        let mut turns = 0;
        let sink = Between(|| {
            turns += 1;
            assert_eq!(fs::read(&f).unwrap(), t.before(1));
            match case {
                0 => Err(std::io::ErrorKind::BrokenPipe.into()),
                1 => fs::write(&f, [t.before(1), b"day\n"].concat()),
                2 => {
                    fs::rename(&f, d.0.join("saved"))?;
                    fs::write(&f, t.before(1))
                }
                _ => {
                    let mut copy = t.before(1).to_vec();
                    copy[10] = b'2';
                    fs::write(&f, copy)
                }
            }
        });
        assert_eq!(t.run(&d, sink), Err((21, usize::from(case != 0))));
        assert_eq!(turns, 1);
        assert!(fs::read(&f).unwrap().len() < t.ends[2]);
    }
}

#[test]
fn two_independently_started_hosts_share_only_one_successful_order() {
    let t = Trial::new();
    let (d, f) = initialize(t.before(0));
    let gate = std::sync::Barrier::new(2);
    let submit = || {
        let mut reply = vec![];
        gate.wait();
        (t.run(&d, &mut reply), reply)
    };
    let mut results = std::thread::scope(|s| {
        let first = s.spawn(submit);
        let second = submit();
        [first.join().unwrap(), second]
    });
    results.sort_by_key(|x| x.0.is_ok());
    assert!(results[0].0.is_err() && results[0].1.is_empty());
    assert!(results[1].0 == Ok(true) && !results[1].1.is_empty());
    assert_eq!(fs::read(f).unwrap(), t.ledger);
}
