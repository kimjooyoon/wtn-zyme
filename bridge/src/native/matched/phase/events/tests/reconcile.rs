use super::*;
use serde_json::Value;
use wtn_zyme::book::{
    effects::forecast::RECORD_BYTES as N,
    fused::history::reconcile::{MAX_REPORT, pin},
};

pub(super) fn record(seed: &[u8], grant: &[String], frame: &[u8]) -> Vec<u8> {
    let mut args = vec![frame[0].to_string()];
    args.extend_from_slice(grant);
    let mut out = vec![];
    assert_eq!(
        Host::record_forecast(&seed.len().to_string(), &args, seed.chain(frame), &mut out),
        Ok(true)
    );
    assert_eq!(out.len(), N);
    assert_eq!(&out[..3], &[151, 1, frame[0]]);
    assert_eq!(hex::encode(&out[35..67]), grant[1]);
    out
}

fn recover(root: &Path, args: &[String], records: &[u8], plan: &[u8]) -> R<Value> {
    let file = root.join("market.deals");
    let before = fs::read(&file).unwrap();
    let mut out = vec![];
    let r = Host::reconcile(root, args, records.chain(plan), &mut out);
    assert_eq!(fs::read(&file).unwrap(), before);
    assert!(r.is_ok() || out.is_empty());
    r?;
    assert!(out.len() <= MAX_REPORT);
    let row: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(row[0], 64);
    assert_eq!(row[1], 150);
    assert_eq!(row[7], args[2]);
    assert_eq!(row[8], args[1]);
    assert_eq!(row[9], args[3]);
    assert_eq!(row[10], false);
    Ok(row)
}

fn args(grant: &[String], records: &[u8], size: usize) -> Vec<String> {
    let n = (records.len() / N).to_string();
    let receipt = pin(&n, records).unwrap();
    assert_eq!(receipt[3], hex::encode(Sha256::digest(records)));
    let mut words = vec![n, receipt[3].as_str().unwrap().into()];
    words.extend_from_slice(grant);
    words[5] = size.to_string();
    words[6] = (8 | words[6].parse::<u8>().unwrap()).to_string();
    words
}

pub(super) fn check(
    root: &Path,
    grant: &[String],
    plan: &[u8],
    saved: &[u8],
    expected: &[u8],
    end: usize,
) {
    assert_eq!(&saved[103..], Sha256::digest(expected).as_slice());
    assert_eq!(
        u32::from_le_bytes(saved[99..103].try_into().unwrap()) as usize,
        expected.len()
    );
    let words = args(grant, saved, expected.len());
    let row = recover(root, &words, saved, plan).unwrap();
    assert_eq!(
        &row.as_array().unwrap()[2..7],
        &[json!(true), json!(1), Value::Null, json!(0), json!(end)]
    );
}

#[test]
fn lost_replies_are_checked_once_in_order_across_fresh_heads_and_gaps() {
    let d = Scratch::new();
    let path = d.0.join("market.deals");
    let mut log = b"deposit p 200\noffer c7 p 50\n".to_vec();
    fs::write(&path, &log).unwrap();
    let mut tickets = vec![];
    let mut records = vec![];
    let mut total = 0;
    for n in [9, 8, 7] {
        let (grant, frame, ticket) = recovery::build(&log, n);
        let saved = record(&log, &grant, &frame);
        total += u32::from_le_bytes(saved[99..103].try_into().unwrap()) as usize;
        records.extend(saved);
        tickets.push(ticket);
        assert_eq!(
            Host::commit_events(
                &d.0,
                &grant,
                &frame[..],
                Interrupt {
                    limit: 0,
                    written: 0
                }
            ),
            Err((21, 0))
        );
        log = fs::read(&path).unwrap();
        if n == 9 {
            log.extend_from_slice(b"cancel c7 p\n");
        }
        log.extend_from_slice(b"day\n");
        fs::write(&path, &log).unwrap();
    }
    let mut a = Agent::open(None).unwrap();
    let join = a.request(&json!([64, 117, tickets])).unwrap();
    let full = a
        .request(&json!([64, 120, join, [7, [[7, 1, 2, 1]]], 65536]))
        .unwrap();
    let (mut read, plan) = resume::recover(&full, &log, total);
    read.pop();
    let words = args(&read, &records, total);
    let call = |args: &[String], records: &[u8], frame: &[u8]| recover(&d.0, args, records, frame);
    let row = call(&words, &records, &plan).unwrap();
    assert_eq!(row[2], true);
    assert_eq!(row[3], 3);
    assert_eq!(row[6], log.len() - 4);
    for (j, field) in [
        (0, "2".to_owned()),
        (1, "00".repeat(32)),
        (2, "00".repeat(32)),
        (3, "ff".repeat(32)),
        (4, (log.len() - 1).to_string()),
        (5, (total - 1).to_string()),
        (6, "7".into()),
        (6, "14".into()),
        (7, "8".into()),
        (8, "7".into()),
    ] {
        let mut wrong = words.clone();
        wrong[j] = field;
        assert!(call(&wrong, &records, &plan).is_err(), "{j}");
    }
    assert!(call(&words, &records, &plan[..plan.len() - 1]).is_err());
    assert!(call(&words, &records, &[plan.as_slice(), &[0]].concat()).is_err());
    let mut altered = records.clone();
    altered[N + 3] ^= 1;
    assert!(pin("3", &altered[..]).is_err());
    assert!(call(&words, &altered, &plan).is_err());
    altered.clone_from(&records);
    for r in altered.as_chunks_mut::<N>().0 {
        r[3] ^= 1;
    }
    assert_eq!(
        call(&args(&read, &altered, total), &altered, &plan),
        Err((31, 1))
    );
    altered.clone_from(&records);
    altered[N + 2] = 128;
    altered[N + 35] ^= 1;
    altered[2 * N + 67] ^= 1;
    altered[2 * N + 99] ^= 2;
    altered[2 * N + 134] ^= 1;
    assert!(call(&words, &altered, &plan).is_err());
    let diff = call(&args(&read, &altered, total), &altered, &plan).unwrap();
    assert_eq!(diff[2], false);
    assert_eq!(diff[4], json!([1, 3]));
    assert_eq!(diff[5], 31);
    let incomplete = args(&read, &records[..2 * N], total);
    assert!(call(&incomplete, &records[..2 * N], &plan).is_err());
    let mut shifted = log.clone();
    *shifted.last_mut().unwrap() = b' ';
    fs::write(&path, &shifted).unwrap();
    assert!(call(&words, &records, &plan).is_err());
    assert_eq!(fs::read(&path).unwrap(), shifted);
}

#[test]
fn receipt_after_judgment_uses_prior_and_original_purses() {
    let seed=b"deposit p 600\ndeposit m 500\njudge j\njudge k\noffer c p 30 m\noffer d p 25\nclaim c m\nclaim d m\ndispute c p\ndispute d p\n";
    let change = b"clear c j\n";
    let (mut words, frame) = seeded(seed, change);
    words[6] = "15".into();
    let mut saved = record(seed, &words, &frame);
    let mut a = Agent::open(None).unwrap();
    let plan = json!([
        117,
        1,
        [[seed.len(), change.len(), words[0], words[1], words[2]]]
    ]);
    let key = hex::encode(
        Sha256::new()
            .chain_update(b"zyme.event.observation.1\0")
            .chain_update(plan.to_string().as_bytes())
            .finalize(),
    );
    let task = a
        .request(&json!([
            64,
            120,
            [64, 117, key, plan, false],
            [7, [[7, 1, 2, 1]]],
            8192
        ]))
        .unwrap();
    let dir = Scratch::new();
    let path = dir.0.join("market.deals");
    fs::write(&path, seed).unwrap();
    let mut reply = vec![];
    assert_eq!(
        Host::commit_events(&dir.0, &words, &frame[..], &mut reply),
        Ok(true)
    );
    let past = fs::read(&path).unwrap();
    let log = [&past[..], b"deposit m 50\nday\n"].concat();
    fs::write(&path, &log).unwrap();
    let (mut grant, read) = resume::recover(&task, &log, reply.len());
    grant.pop();
    check(&dir.0, &grant, &read, &saved, &reply, past.len());
    saved[103] ^= 1;
    let mut limited = args(&grant, &saved, reply.len());
    limited[6] = "7".into();
    assert!(recover(&dir.0, &limited, &saved, &read).is_err());
}
