use super::*;
mod effects;
mod history;
mod matrix;
mod order;
mod program;
mod reconcile;
mod recovery;
mod replies;
mod resume;
mod sequence;
mod session;
mod snapshot;
mod windows;
use crate::native::matched::check::{Interrupt, Scratch};
use serde_json::json;
use sha2::{Digest, Sha256};
use wtn_zyme::{Agent, book::post};

const TEXT: &[u8] = b"deposit p 100\noffer c7 p 50\ncancel c7 p\n";
fn packet(text: &[u8]) -> (Vec<String>, Vec<u8>) {
    seeded(b"", text)
}
fn seeded(seed: &[u8], text: &[u8]) -> (Vec<String>, Vec<u8>) {
    selected(seed, text, [7, 1, 2, 1], [7, 8])
}
fn selected(
    seed: &[u8],
    text: &[u8],
    span: [i32; 4],
    [low, high]: [u16; 2],
) -> (Vec<String>, Vec<u8>) {
    let pin: Revision = Sha256::digest(seed).into();
    let scan = Agent::open(None)
        .unwrap()
        .request(&json!([64, 112, hex::encode(pin), 7, [span], 2048]))
        .unwrap();
    let map = hex::decode(scan[5].as_str().unwrap()).unwrap();
    let mut frame = vec![114, 1];
    frame.extend((map.len() as u16).to_le_bytes());
    frame.extend(map);
    frame.extend(text);
    let mut words = vec![
        hex::encode(pin),
        hex::encode(post::seal(114, &pin, &frame)),
        hex::encode(Sha256::digest(text)),
    ];
    words.extend([524287, 4096, 1048576, 7].map(|n| n.to_string()));
    words.extend([low, high].map(|n| n.to_string()));
    (words, frame)
}

#[test]
fn sparse_post_commit_includes_closed_open_and_hidden_names_without_replaying() {
    for seed in [
        b"".as_slice(),
        b"deposit q 100\noffer other q 5\noffer c65535 q 6\n",
    ] {
        for span in [[0, 1, 4096, 1], [1023, -1, 1024, 32], [1, 2, 512, 2]] {
            let d = Scratch::new();
            let file = d.0.join("market.deals");
            fs::write(&file, seed).unwrap();
            let text =
                b"deposit p 100\noffer c0 p 10\noffer c7 p 50\ncancel c7 p\noffer c1023 p 10\n";
            let (args, frame) = selected(seed, text, span, [0, 4095]);
            let mut denied = args.clone();
            denied[8] = "1022".into();
            let mut out = vec![];
            assert_eq!(
                Host::commit_events(&d.0, &denied, &frame[..], &mut out),
                Err((18, 1))
            );
            assert_eq!(fs::read(&file).unwrap(), seed);
            assert!(out.is_empty());
            assert_eq!(
                Host::commit_events(&d.0, &args, &frame[..], &mut out),
                Ok(true)
            );
            let scan = &frame[4..frame.len() - text.len()];
            let plan = Plan::open(scan, &wtn_zyme::book::phase::seal(scan)).unwrap();
            let mut want = b"{\"added\":5}\n".to_vec();
            want.extend(
                plan.render(0, |id| match id {
                    0 | 1023 => Some("offered"),
                    7 => Some("cancelled"),
                    _ => None,
                })
                .unwrap(),
            );
            assert_eq!(out, want);
            assert_eq!(
                Host::commit_events(&d.0, &args, &frame[..], std::io::sink()),
                Err((19, 0))
            );
            assert_eq!(fs::read(&file).unwrap(), [seed, text].concat());
        }
    }
}

#[test]
fn exact_approval_and_every_grant_are_required_before_access() {
    let dir = Scratch::new();
    let (args, frame) = packet(TEXT);
    let mut out = vec![];
    for (index, word) in [
        (2, "00".repeat(32)),
        (3, "18".into()),
        (4, "2".into()),
        (5, (TEXT.len() - 1).to_string()),
        (6, "3".into()),
        (7, "8".into()),
        (8, "7".into()),
    ] {
        let mut changed = args.clone();
        changed[index] = word;
        assert_eq!(
            Host::commit_events(&dir.0, &changed, &frame[..], &mut out)
                .unwrap_err()
                .0,
            18
        );
    }
    for i in 0..frame.len() {
        let mut bad = frame.clone();
        bad[i] ^= 1;
        let err = Host::commit_events(&dir.0, &args, &bad[..], &mut out)
            .unwrap_err()
            .0;
        assert!(matches!(err, 9 | 25 | 31));
        assert!(Host::commit_events(&dir.0, &args, &frame[..i], &mut out).is_err());
    }
    for row in [
        "key admin x\n",
        "day\n\n",
        "deposit a 0002\n",
        "season \n",
        "pay a b 1 #x\n",
        "day\r\n",
        "claim c7 m ABCD\n",
        "day",
        "offer c7 p 20 ~x\n",
    ] {
        let (args, bytes) = packet(row.as_bytes());
        assert!(
            matches!(
                Host::commit_events(&dir.0, &args, &bytes[..], &mut out),
                Err((4 | 27, _))
            ),
            "{row}"
        );
    }
    assert!(out.is_empty() && !dir.0.join("market.deals").exists());
}

#[test]
fn refusal_index_and_rollback_match_the_entire_submission() {
    let dir = Scratch::new();
    let file = dir.0.join("market.deals");
    fs::write(&file, b"").unwrap();
    for i in 0..=3 {
        let mut failed = TEXT
            .split_inclusive(|c| *c == 10)
            .take(i)
            .flatten()
            .copied()
            .collect::<Vec<_>>();
        failed.extend(b"cancel c8 p\n");
        let (args, b) = packet(&failed);
        let mut out = vec![];
        assert_eq!(
            Host::commit_events(&dir.0, &args, &b[..], &mut out),
            Err((26, i + 1))
        );
        assert!(out.is_empty() && fs::read(&file).unwrap().is_empty());
    }
    let (mut words, frame) = packet(b"deposit p 20\ncancel c8 p\n");
    words[6] = "23".to_owned();
    let mut out = Vec::new();
    assert_eq!(
        Host::commit_events(&dir.0, &words, &frame[..], &mut out),
        Ok(false)
    );
    let reason: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(reason["statement"], 2);
    assert!(reason["error"].is_string());
    assert!(fs::read(&file).unwrap().is_empty());
    fs::write(&file, b"key a 1234\n").unwrap();
    let (args, b) = packet(TEXT);
    assert_eq!(
        Host::commit_events(&dir.0, &args, &b[..], std::io::sink()),
        Err((18, 0))
    );
    assert_eq!(fs::read(&file).unwrap(), b"key a 1234\n");
}

#[test]
fn interrupted_reply_never_repeats_the_committed_batch() {
    let (args, frame) = packet(TEXT);
    for limit in [0, 1, 12, 64, 65536] {
        let d = Scratch::new();
        let file = d.0.join("market.deals");
        fs::write(&file, b"").unwrap();
        assert_eq!(
            Host::commit_events(&d.0, &args, &frame[..], Interrupt { limit, written: 0 }),
            Err((21, 0))
        );
        let mut out = vec![];
        assert_eq!(
            Host::commit_events(&d.0, &args, &frame[..], &mut out),
            Err((19, 0))
        );
        assert!(out.is_empty());
        assert_eq!(fs::read(&file).unwrap(), TEXT);
    }
}

#[test]
fn two_verified_writers_cannot_both_advance_one_revision() {
    let (args, frame) = packet(TEXT);
    let d = Scratch::new();
    let file = d.0.join("market.deals");
    fs::write(&file, b"").unwrap();
    let barrier = std::sync::Barrier::new(2);
    let run = || {
        let mut out = vec![];
        barrier.wait();
        let r = Host::commit_events(&d.0, &args, &frame[..], &mut out);
        (r, out)
    };
    let (a, b) = std::thread::scope(|s| {
        let j = s.spawn(run);
        let b = run();
        (j.join().unwrap(), b)
    });
    let (ok, stale) = if a.0.is_ok() { (a, b) } else { (b, a) };
    assert_eq!(ok.0, Ok(true));
    assert!(
        ok.1.starts_with(
            b"{\"added\":3}\n{\"counts\":{\"cancelled\":1,\"missing\":1},\"day\":0}\n"
        )
    );
    assert_eq!(stale, (Err((19, 0)), vec![]));
    assert_eq!(fs::read(&file).unwrap(), TEXT);
}

#[test]
fn single_judgment_requires_separate_receipt_access() {
    let seed = b"deposit p 600\ndeposit m 500\njudge j\njudge k\noffer c p 30 m\noffer d p 25\nclaim c m\nclaim d m\ndispute c p\ndispute d p\n";
    let row = b"clear c j\n";
    let dir = Scratch::new();
    let file = dir.0.join("market.deals");
    fs::write(&file, seed).unwrap();
    let (mut words, frame) = seeded(seed, row);
    let mut answer = vec![];
    assert_eq!(
        Host::commit_events(&dir.0, &words, &frame[..], &mut answer),
        Err((18, 0))
    );
    assert!(answer.is_empty());
    assert_eq!(fs::read(&file).unwrap(), seed);
    words[6] = "15".to_owned();
    Host::commit_events(&dir.0, &words, &frame[..], &mut answer).unwrap();
    assert!(answer.starts_with(
        b"{\"added\":1,\"by\":\"m\",\"claim\":\"paid_later\",\"gets\":{\"j\":2,\"m\":28}}\n"
    ));
    assert_eq!(fs::read(&file).unwrap(), [seed.as_slice(), row].concat());
}

#[test]
fn batch_name_checks_use_the_pre_commit_ledger() {
    let seed = b"deposit seller 100\n";
    let dir = Scratch::new();
    let file = dir.0.join("market.deals");
    fs::write(&file, seed).unwrap();
    for text in [
        "grant SELLER 12\n",
        "deposit sel1er 10\n",
        "pay seller sel1er 10\n",
        "offer c1 seller 8 sel1er\n",
        "day\ndeposit sel1er 1\n",
    ] {
        let (words, frame) = seeded(seed, text.as_bytes());
        let mut answer = vec![];
        assert_eq!(
            Host::commit_events(&dir.0, &words, &frame[..], &mut answer),
            Err((26, text.lines().count()))
        );
        assert!(answer.is_empty());
        assert_eq!(fs::read(&file).unwrap(), seed);
    }
}
