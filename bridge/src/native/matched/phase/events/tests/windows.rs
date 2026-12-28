use super::*;
use serde_json::Value;

pub(super) fn build(seed: &[u8], ranges: Value) -> (Vec<String>, Vec<u8>, Value) {
    prepare(128, seed, ranges)
}
pub(super) fn prepare(op: u8, seed: &[u8], ranges: Value) -> (Vec<String>, Vec<u8>, Value) {
    let src = json!([2, [[0, 1, [112]], [1, 0], [5, 1, [0, 1]], [5, 17, []]]]);
    let mut agent = Agent::open(None).unwrap();
    let key = agent.request(&json!([45, src])).unwrap();
    let pin = hex::encode(Sha256::digest(seed));
    let data = b"deposit p 30\nday\n";
    let digest = hex::encode(Sha256::digest(data));
    let q = json!([64, op, pin, key[1], src, [30], ranges, 0]);
    let p = agent.prepare_commit(&q).unwrap();
    let info = p.header();
    assert_eq!(agent.request(&q).unwrap(), info);
    assert_eq!(info[3], Value::Null);
    let receipt = agent
        .request(&json!([64, 117, seed.len(), digest, q]))
        .unwrap();
    let restart = agent
        .request(&json!([64, 129, seed.len(), digest, q, 16384]))
        .unwrap();
    assert_eq!(restart[2], receipt);
    assert_eq!(
        restart[3],
        agent
            .request(&json!([64, 120, receipt, [op, q[6]], 16384]))
            .unwrap()
    );
    assert_eq!(restart[4], info[2][2]);
    assert_eq!(restart[5], false);
    let mut args = vec![pin, info[1][3].as_str().unwrap().to_owned(), digest];
    let s = &info[2];
    args.extend(
        [
            s[1].clone(),
            s[0].clone(),
            json!(data.len()),
            json!(1),
            s[5][2].clone(),
            s[5][3].clone(),
            s[2].clone(),
            s[5][4].clone(),
        ]
        .map(|v| v.to_string()),
    );
    let frame = p
        .release(
            &revision(&args[1]).unwrap(),
            wtn_zyme::book::fused::windows::MAX_FRAME,
        )
        .unwrap();
    (args, frame, receipt)
}

fn replace(args: &mut [String], frame: &mut Vec<u8>, data: &[u8]) {
    frame.truncate(4 + u16::from_le_bytes([frame[2], frame[3]]) as usize);
    frame.extend(data);
    args[1] = hex::encode(post::seal(128, &revision(&args[0]).unwrap(), frame));
    args[2] = hex::encode(Sha256::digest(data));
    args[3] = "524287".into();
    args[4] = "4096".into();
    args[5] = data.len().to_string();
}

#[test]
fn grants_cover_logical_positions_not_union_and_inner_limits_are_exact() {
    let d = Scratch::new();
    let (args, frame, _) = build(b"", json!([[7, 2, 0, 4], [6, 2]]));
    assert_eq!(frame[4], 127);
    assert_eq!(args[9], "10");
    let mut out = vec![];
    for (i, word) in [
        (1, "00".repeat(32)),
        (2, "00".repeat(32)),
        (3, "1".into()),
        (4, "1".into()),
        (5, "1".into()),
        (6, "2".into()),
        (7, "7".into()),
        (8, "7".into()),
        (9, "9".into()),
        (10, "1919".into()),
    ] {
        let mut bad = args.clone();
        bad[i] = word;
        assert_eq!(
            Host::commit_windows(&d.0, &bad, &frame[..], &mut out)
                .unwrap_err()
                .0,
            if i == 1 { 31 } else { 18 }
        );
    }
    for i in 0..frame.len() {
        let mut bad = frame.clone();
        bad[i] ^= 1;
        assert!(Host::commit_windows(&d.0, &args, &bad[..], &mut out).is_err());
        assert!(Host::commit_windows(&d.0, &args, &frame[..i], &mut out).is_err());
    }
    for i in [6, 38] {
        let mut bad = frame.clone();
        bad[i] ^= 1;
        let mut words = args.clone();
        words[1] = hex::encode(post::seal(128, &revision(&words[0]).unwrap(), &bad));
        assert_eq!(
            Host::commit_windows(&d.0, &words, &bad[..], &mut out),
            Err((31, 0))
        );
    }
    assert!(Host::commit_events(&d.0, &args[..9], &frame[..], &mut out).is_err());
    assert!(!d.0.join("market.deals").exists() && out.is_empty());
}

#[test]
fn old_and_new_submissions_compete_for_one_pin_and_only_the_winner_answers() {
    let d = Scratch::new();
    let file = d.0.join("market.deals");
    fs::write(&file, b"").unwrap();
    let (a, f) = packet(TEXT);
    let (mut b, mut g, _) = build(b"", json!([[7, 2], [6, 3], [7, 2]]));
    replace(&mut b, &mut g, TEXT);
    let barrier = std::sync::Barrier::new(2);
    let run = |new| {
        let mut out = vec![];
        barrier.wait();
        let result = if new {
            Host::commit_windows(&d.0, &b, &g[..], &mut out)
        } else {
            Host::commit_events(&d.0, &a, &f[..], &mut out)
        };
        (result, out)
    };
    let (left, right) = std::thread::scope(|s| {
        let j = s.spawn(|| run(false));
        let r = run(true);
        (j.join().unwrap(), r)
    });
    let (ok, stale) = if left.0 == Ok(true) {
        (left, right)
    } else {
        (right, left)
    };
    assert_eq!(ok.0, Ok(true));
    assert!(
        ok.1.starts_with(
            b"{\"added\":3}\n{\"counts\":{\"cancelled\":1,\"missing\":1},\"day\":0}\n"
        )
    );
    assert_eq!(stale, (Err((19, 0)), vec![]));
    assert_eq!(fs::read(file).unwrap(), TEXT);
}

#[test]
fn poststate_in_request_order_and_no_partial_view_on_rollback() {
    let d = Scratch::new();
    let file = d.0.join("market.deals");
    let (mut a, mut f, _) = build(b"", json!([[7, 2], [6, 3], [0, 1], [7, 2]]));
    let mut out = vec![];
    fs::write(&file, b"").unwrap();
    for i in 0..=3 {
        let mut data = TEXT
            .split_inclusive(|c| *c == 10)
            .take(i)
            .flatten()
            .copied()
            .collect::<Vec<_>>();
        data.extend(b"cancel c9 p\n");
        replace(&mut a, &mut f, &data);
        assert_eq!(
            Host::commit_windows(&d.0, &a, &f[..], &mut out),
            Err((26, i + 1))
        );
        assert!(out.is_empty() && fs::read(&file).unwrap().is_empty());
    }
    replace(&mut a, &mut f, TEXT);
    assert_eq!(Host::commit_windows(&d.0, &a, &f[..], &mut out), Ok(true));
    let rows: Vec<Value> = serde_json::Deserializer::from_slice(&out)
        .into_iter()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(
        json!(rows),
        json!([{"added":3},{"counts":{"cancelled":1,"missing":1},"day":0},
        {"counts":{"cancelled":1,"missing":2},"day":0},{"counts":{"missing":1},"day":0},
        {"counts":{"cancelled":1,"missing":1},"day":0}])
    );
    assert_eq!(fs::read(file).unwrap(), TEXT);
}

#[test]
fn interrupted_replies_recover_without_another_submission_for_both_plans() {
    for (op, ranges) in [
        (126, json!([[0, 64, 64, 8]])),
        (127, json!([[5, 20], [7, 1], [0, 5]])),
    ] {
        let d = Scratch::new();
        let file = d.0.join("market.deals");
        fs::write(&file, TEXT).unwrap();
        let (a, f, t) = build(TEXT, ranges);
        assert_eq!(f[4], op);
        assert_eq!(recovery::query(&d.0, &t, 500).unwrap()[2], json!([0]));
        assert_eq!(
            Host::commit_windows(
                &d.0,
                &a,
                &f[..],
                Interrupt {
                    limit: 2,
                    written: 0
                }
            ),
            Err((21, 0))
        );
        let expected = [TEXT, b"deposit p 30\nday\n"].concat();
        for _ in 0..2 {
            let r = recovery::query(&d.0, &t, 500).unwrap();
            assert_eq!(r[2], json!([1]));
            assert_eq!(r[6]["retry"], false);
            assert_eq!(r[6]["attribution"], Value::Null);
            assert_eq!(fs::read(&file).unwrap(), expected);
        }
    }
}
