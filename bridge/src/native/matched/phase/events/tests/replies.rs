use super::*;
use wtn_zyme::book::{effects::forecast::RECORD_BYTES, fused::history::reconcile::page};

fn hash(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

fn scoped(grant: &[String], records: &[u8], at: usize, limit: usize) -> Vec<String> {
    let fields = [
        (records.len() / RECORD_BYTES).to_string(),
        hash(records),
        grant[0].clone(),
        grant[1].clone(),
        at.to_string(),
        limit.to_string(),
    ];
    let slice = page::quote(&fields, records).unwrap();
    let mut args = vec![
        fields[0].clone(),
        fields[1].clone(),
        slice[2].as_str().unwrap().to_owned(),
        fields[4].clone(),
        fields[5].clone(),
    ];
    args.extend_from_slice(grant);
    args
}

fn collect(root: &Path, args: &[String], records: &[u8], frame: &[u8]) -> R<Vec<u8>> {
    let mut bytes = vec![];
    let result = Host::replies(root, args, records.chain(frame), &mut bytes);
    assert!(result.is_ok() || bytes.is_empty());
    result.map(|_| bytes)
}

pub(super) fn mixed(root: &Path, grant: &[String], records: &[u8], frame: &[u8], len: usize) {
    let mut read = grant.to_vec();
    read[4] = "31".into();
    let words = scoped(&read, records, 0, len);
    let raw = collect(root, &words, records, frame).unwrap();
    assert_eq!(raw.len(), len);
    let mut tail = raw.as_slice();
    let (records, tail_bytes) = records.as_chunks::<RECORD_BYTES>();
    assert!(tail_bytes.is_empty());
    for row in records {
        let n = u32::from_le_bytes(row[99..103].try_into().unwrap()) as usize;
        let (reply, rest) = tail.split_at(n);
        assert_eq!(&row[103..], Sha256::digest(reply).as_slice());
        tail = rest;
    }
    assert!(tail.is_empty());
}

#[test]
fn distinct_read_grant_only_after_every_prefix_matches() {
    let root = Scratch::new();
    let file = root.0.join("market.deals");
    let mut log = b"deposit p 200\noffer c7 p 50\n".to_vec();
    fs::write(&file, &log).unwrap();
    let mut records = Vec::new();
    let mut tickets = Vec::new();
    let mut expected = Vec::new();
    let mut cut = 0;
    for sum in [9, 8, 7] {
        let (grant, code, ticket) = recovery::build(&log, sum);
        let saved = reconcile::record(&log, &grant, &code);
        let mut answer = Vec::new();
        assert_eq!(
            Host::commit_events(&root.0, &grant, &code[..], &mut answer),
            Ok(true)
        );
        assert_eq!(Sha256::digest(&answer).as_slice(), &saved[103..]);
        expected.extend(answer);
        records.extend(saved);
        tickets.push(ticket);
        log = fs::read(&file).unwrap();
        if sum == 9 {
            cut = expected.len();
            log.extend_from_slice(b"cancel c7 p\n");
        }
        log.extend_from_slice(b"day\n");
        fs::write(&file, &log).unwrap();
    }
    let mut a = Agent::open(None).unwrap();
    let join = a.request(&json!([64, 117, tickets])).unwrap();
    let full = a
        .request(&json!([64, 120, join, [7, [[7, 1, 2, 1]]], 65536]))
        .unwrap();
    let (mut read, plan) = resume::recover(&full, &log, expected.len());
    read.pop();
    read[4] = "31".into();
    let run = |args: &[String], rows: &[u8]| collect(&root.0, args, rows, &plan);
    for (at, n) in [
        (0, 1),
        (cut - 1, 15),
        (cut, expected.len()),
        (expected.len() - 1, 1),
    ] {
        let args = scoped(&read, &records, at, n);
        assert_eq!(
            run(&args, &records).unwrap(),
            expected[at..(at + n).min(expected.len())]
        );
    }
    let args = scoped(&read, &records, 0, 8);
    for (id, bad) in [
        (2, "11".repeat(32)),
        (3, "1".into()),
        (4, "9".into()),
        (5, "11".repeat(32)),
        (6, "00".repeat(32)),
        (7, (log.len() - 1).to_string()),
        (8, (expected.len() - 1).to_string()),
        (9, "15".into()),
        (9, "23".into()),
        (9, "30".into()),
        (10, "8".into()),
        (11, "7".into()),
    ] {
        let mut words = args.clone();
        words[id] = bad;
        assert!(run(&words, &records).is_err(), "{id}");
    }
    for i in [35, 67, 99, 103] {
        let mut changed = records.clone();
        changed[2 * RECORD_BYTES + i] ^= 1;
        let forged = scoped(&read, &changed, 0, 8);
        assert!(run(&forged, &changed).is_err());
    }
    assert_eq!(fs::read(&file).unwrap(), log);
    log.extend_from_slice(b"day\n");
    fs::write(&file, &log).unwrap();
    assert!(run(&args, &records).is_err());
    read[1] = hash(&log);
    read[2] = log.len().to_string();
    let fresh = scoped(&read, &records, 0, 8);
    let mut stale = fresh.clone();
    stale[2] = args[2].clone();
    assert!(run(&stale, &records).is_err());
    assert_eq!(run(&fresh, &records).unwrap(), expected[..8]);
    assert_eq!(fs::read(&file).unwrap(), log);
}
