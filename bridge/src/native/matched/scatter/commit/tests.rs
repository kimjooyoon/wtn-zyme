use super::*;
mod phases;
use crate::native::matched::check::{Interrupt, Scratch};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use wtn_zyme::Agent;

fn pin(bytes: &[u8]) -> Revision {
    Sha256::digest(bytes).into()
}

fn grant() -> Scope {
    Scope::parse(
        "3",
        &[511, 0, 65535, 0, 65535, 0, 65535, 2000, 1000, 10].map(|v| v.to_string()),
    )
    .unwrap()
}

fn compile(seed: &[u8], writes: Value, queries: Value) -> (Revision, Revision, Vec<u8>) {
    let rev = pin(seed);
    let plan = Agent::open(None)
        .unwrap()
        .request(&json!([
            64,
            104,
            hex::encode(rev),
            writes,
            queries,
            2 * fused::MAX_BYTES
        ]))
        .unwrap();
    let tag = revision(plan[1][3].as_str().unwrap()).unwrap();
    (rev, tag, hex::decode(plan[3].as_str().unwrap()).unwrap())
}

#[test]
fn denied_key_and_final_write_never_publish_an_earlier_prefix() {
    let dir = Scratch::new();
    let path = dir.0.join("market.deals");
    let rows = json!([[2, 1, 0, 20], [5, 1, 12, 4], [7, 1, 2, 6]]);
    let queries = json!([[1], [1], [1, 12], [1], [2]]);
    let (rev, tag, bytes) = compile(b"", rows, queries);
    let mut output = Vec::new();
    for (index, cap, at) in [
        (0, 510, 0),
        (2, 1, 4),
        (4, 11, 1),
        (6, 1, 2),
        (7, 29, 2),
        (8, 19, 0),
        (9, 2, 2),
    ] {
        let mut words = grant().words();
        words[index] = cap;
        let s = Scope::parse("3", &words.map(|v| v.to_string())).unwrap();
        assert_eq!(
            Host::commit_map(&dir.0, s, rev, tag, &bytes[..], &mut output),
            Err((18, at))
        );
    }
    let mut bad = bytes.clone();
    *bad.last_mut().unwrap() = 255;
    let seal = post::seal(104, &rev, &bad);
    assert_eq!(
        Host::commit_map(&dir.0, grant(), rev, seal, &bad[..], &mut output),
        Err((27, 2))
    );
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert!(Host::commit_map(&dir.0, grant(), rev, tag, &trailing[..], &mut output).is_err());
    assert!(!path.exists() && output.is_empty());
    let seed = b"deposit a1 13\n";
    fs::write(&path, seed).unwrap();
    for pos in 0..5 {
        let mut writes = vec![[2, 1, 0, 1]; 5];
        writes[pos] = [4, 1, 0, 50];
        let (rev, tag, bytes) = compile(seed, json!(writes), json!([[1]]));
        assert_eq!(
            Host::commit_map(&dir.0, grant(), rev, tag, &bytes[..], &mut output),
            Err((7, pos))
        );
        assert_eq!(fs::read(&path).unwrap(), seed);
        assert!(output.is_empty());
    }
}

#[test]
fn late_interrupt_has_no_retry_and_reconciliation_sees_the_single_commit() {
    let (rev, tag, bytes) = compile(b"", json!([[2, 0, 0, 100]]), json!([[0], [1], [0]]));
    for limit in [0, 1, 12, 13, 15, 75, usize::MAX] {
        let dir = Scratch::new();
        let mut writer = Interrupt { limit, written: 0 };
        let submit =
            |out: &mut dyn Write| Host::commit_map(&dir.0, grant(), rev, tag, &bytes[..], out);
        assert!(matches!(submit(&mut writer), Err((21, _))));
        let mut echo = Vec::new();
        assert_eq!(submit(&mut echo), Err((19, 0)));
        assert!(echo.is_empty());
        let state = b"deposit a0 100\n";
        assert_eq!(fs::read(dir.0.join("market.deals")).unwrap(), state);
        let read =
            wtn_zyme::book::scatter::encode(&pin(state), [Ok((0, None))].into_iter()).unwrap();
        Host::scatter(
            &dir.0,
            Scope::read_range(&[]).unwrap(),
            wtn_zyme::book::scatter::seal(&read),
            &read[..],
            &mut echo,
        )
        .unwrap();
        assert_eq!(serde_json::from_slice::<Value>(&echo).unwrap()["has"], 100);
    }
}

#[test]
fn retained_reads_do_not_move_with_the_live_head() {
    let dir = Scratch::new();
    let (rev, tag, bytes) = compile(
        b"",
        json!([[2, 1, 0, 7], [5, 1, 9, 2]]),
        json!([[1], [1, 9], [1], [1, 10], [1, 99]]),
    );
    let mut header = Vec::new();
    let (writes, program) = prepare(&bytes[..], &mut header, &grant(), &rev, &tag).unwrap();
    let mut host = Host::open(&dir.0, grant()).unwrap();
    let (head, mut store) = host.commit_matched(true, rev, writes).unwrap();
    let mut next = Host::open(&dir.0, grant()).unwrap();
    next.matched_add(
        true,
        revision(&head).unwrap(),
        &b"cancel c9 a1\n"[..],
        Vec::new(),
    )
    .unwrap();
    let mut out = vec![];
    Source::projected(store.retained(&head).unwrap().unwrap())
        .emit(&program, &mut out)
        .unwrap();
    let rows: Vec<Value> = serde_json::Deserializer::from_slice(&out)
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[0], rows[2]);
    assert_eq!(rows[0]["has"], 5);
    assert_eq!(rows[1]["held"][0]["claim"], "c9");
    assert_eq!(rows[3], rows[1]);
    assert_eq!(rows[4]["held"], json!([]));
}

#[test]
fn denial_at_zero_still_checks_the_tail_before_opening_a_host() {
    let dir = Scratch::new();
    let (rev, tag, mut wire) = compile(b"", json!(vec![[2, 1, 0, 1]; 1033]), json!([[1]]));
    let mut words = grant().words();
    words[0] = 1;
    let deny = || Scope::parse("3", &words.map(|x| x.to_string())).unwrap();
    let mut out = Vec::new();
    let mut run = |s: &[u8]| Host::commit_map(&dir.0, deny(), rev, tag, s, &mut out);
    assert_eq!(run(&wire), Err((18, 0)));
    assert_eq!(run(&wire[..wire.len() - 1]), Err((25, 0)));
    *wire.last_mut().unwrap() ^= 1;
    assert_eq!(run(&wire), Err((31, 0)));
    assert!(out.is_empty() && !dir.0.join("market.deals").exists())
}
