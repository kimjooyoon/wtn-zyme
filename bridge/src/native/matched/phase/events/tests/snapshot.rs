use super::resume::{read, recover};
use super::*;
use serde_json::Value;
mod join;
const SEED: &[u8] = b"deposit p 200\noffer c7 p 50\noffer c3 p 20\ncancel c3 p\n";
const WRITE: &[u8] = b"deposit p 30\nday\n";
fn source(ids: &str) -> Value {
    json!(format!(
        "phase_counts {ids}\nphases {ids}\nphase_runs {ids}\n"
    ))
}
fn prepare(ids: &str) -> (Vec<String>, Vec<u8>, Value) {
    let q = source(ids);
    let (mut grant, frame, ticket) = windows::prepare(142, SEED, q.clone());
    grant[6] = "7".into();
    let plan = Agent::open(None)
        .unwrap()
        .request(&json!([64, 120, ticket, [142, q], 8192]))
        .unwrap();
    (grant, frame, plan)
}
fn submit(root: &Path, args: &[String], frame: &[u8]) -> R<Vec<u8>> {
    let mut out = Vec::new();
    let result = Host::commit_snapshot(root, args, frame, &mut out);
    if result.is_err() {
        assert!(out.is_empty())
    }
    result.and_then(|ok| ok.then_some(out).ok_or((26, 0)))
}
fn retag(grant: &mut [String], frame: &[u8]) {
    grant[1] = hex::encode(post::seal(142, &revision(&grant[0]).unwrap(), frame));
}

#[test]
fn snapshot_grants_before_any_change_and_no_partial_appends() {
    let d = Scratch::new();
    let file = d.0.join("market.deals");
    fs::write(&file, SEED).unwrap();
    for (ids, mode, n) in [("c7 c3 c3 c0", 141, 4), ("c7 c6 c5 c4 c3 c2 c1 c0", 112, 8)] {
        let (words, f, _) = prepare(ids);
        assert_eq!(f[4], mode);
        let reply = 1152 + 2 * n;
        assert_eq!(
            words[7..],
            [
                "0".into(),
                "7".into(),
                (n * 3).to_string(),
                reply.to_string()
            ]
        );
        for (i, val) in [
            (0, "01".repeat(32)),
            (1, "00".repeat(32)),
            (2, "02".repeat(32)),
            (3, "2".into()),
            (4, "1".into()),
            (5, "1".into()),
            (6, "3".into()),
            (7, "1".into()),
            (8, "6".into()),
            (9, (n * 3 - 1).to_string()),
            (10, (reply - 1).to_string()),
        ] {
            let mut grant = words.clone();
            grant[i] = val;
            assert!(submit(&d.0, &grant, &f).is_err(), "{mode}/{i}");
        }
        for i in 0..f.len() {
            let mut bad = f.clone();
            bad[i] ^= 1;
            assert!(submit(&d.0, &words, &bad).is_err(), "{mode}/{i}");
            assert!(submit(&d.0, &words, &bad[..i]).is_err());
        }
        for i in [2, 3, 4, 5, 7, 38] {
            let mut bad = f.clone();
            bad[i] ^= 128;
            let mut g = words.clone();
            retag(&mut g, &bad);
            assert!(submit(&d.0, &g, &bad).is_err(), "{mode}/{i}");
        }
        let mut bad = f.clone();
        bad.truncate(f.len() - WRITE.len());
        let text = b"deposit p 30\ncancel c3 p\n";
        bad.extend(text);
        let mut g = words.clone();
        retag(&mut g, &bad);
        g[2] = hex::encode(Sha256::digest(text));
        g[3] = "34".into();
        g[5] = text.len().to_string();
        assert_eq!(submit(&d.0, &g, &bad).unwrap_err(), (26, 2));
        assert_eq!(fs::read(&file).unwrap(), SEED);
    }
}

#[test]
fn lost_snapshot_recovers_same_cut_without_repeating_events() {
    for ids in ["c7 c3 c3 c0", "c7 c6 c5 c4 c3 c2 c1 c0"] {
        let d = Scratch::new();
        let file = d.0.join("market.deals");
        fs::write(&file, SEED).unwrap();
        let (g, f, t) = prepare(ids);
        let (missing, wire) = recover(&t, SEED, 4096);
        assert_eq!(read(&d.0, &missing, &wire).unwrap_err().0, 19);
        assert_eq!(
            Host::commit_snapshot(
                &d.0,
                &g,
                &f[..],
                Interrupt {
                    limit: 13,
                    written: 0
                }
            ),
            Err((21, 0))
        );
        let cut = [SEED, WRITE].concat();
        assert_eq!(fs::read(&file).unwrap(), cut);
        let (first, _) = recover(&t, &cut, 4096);
        let expected = read(&d.0, &first, &wire).unwrap();
        let rows = expected
            .split(|b| *b == 10)
            .filter(|r| !r.is_empty())
            .map(|r| serde_json::from_slice::<Value>(r).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|r| r["day"] == 1));
        if f[4] == 141 {
            assert_eq!(
                rows[0]["counts"],
                json!({"cancelled":2,"missing":1,"offered":1})
            );
            assert_eq!(rows[1]["codes"], "ABBC");
            assert_eq!(rows[2], rows[1]);
        }
        let later = [&cut[..], b"cancel c7 p\nday\n"].concat();
        fs::write(&file, &later).unwrap();
        let (after, _) = recover(&t, &later, expected.len());
        assert_eq!(read(&d.0, &after, &wire).unwrap(), expected);
        for (k, v) in [
            (0, "00".repeat(32)),
            (1, "00".repeat(32)),
            (3, (expected.len() - 1).to_string()),
            (4, "3".into()),
            (5, "1".into()),
            (6, "6".into()),
            (7, (t[3][1].as_u64().unwrap() - 1).to_string()),
        ] {
            let mut g = after.clone();
            g[k] = v;
            assert!(read(&d.0, &g, &wire).is_err(), "{k}");
        }
        for i in 12..wire.len() {
            let mut bad = wire.clone();
            bad[i] ^= 1;
            assert!(read(&d.0, &after, &bad).is_err(), "{i}");
        }
        let mut trailing = wire.clone();
        trailing.push(0);
        assert!(read(&d.0, &after, &trailing).is_err());
        assert_eq!(fs::read(&file).unwrap(), later);
    }
}

#[test]
fn identical_snapshot_grants_cannot_publish_twice() {
    let d = Scratch::new();
    let file = d.0.join("market.deals");
    fs::write(&file, SEED).unwrap();
    let (g, f, t) = prepare("c7 c3 c3 c0");
    let barrier = std::sync::Barrier::new(2);
    let attempt = || {
        barrier.wait();
        submit(&d.0, &g, &f)
    };
    let (a, b) = std::thread::scope(|s| {
        let other = s.spawn(attempt);
        (attempt(), other.join().unwrap())
    });
    let (ok, no) = if a.is_ok() { (a, b) } else { (b, a) };
    assert_eq!(no.unwrap_err().0, 19);
    let expected = [SEED, WRITE].concat();
    assert_eq!(fs::read(&file).unwrap(), expected);
    let (args, wire) = recover(&t, &expected, 4096);
    let answer = read(&d.0, &args, &wire).unwrap();
    assert_eq!(ok.unwrap(), [&b"{\"added\":2}\n"[..], &answer].concat());
}

#[test]
fn shared_snapshot_map_replays_selected_cuts_but_validates_all_them() {
    let d = Scratch::new();
    let file = d.0.join("market.deals");
    let mut log = SEED.to_vec();
    fs::write(&file, &log).unwrap();
    let q = source("c7 c3 c3 c0");
    let mut tickets = vec![];
    let mut views = vec![];
    for _ in 0..3 {
        let (mut g, frame, t) = windows::prepare(142, &log, q.clone());
        g[6] = "7".into();
        let r = submit(&d.0, &g, &frame).unwrap();
        views.push(r.strip_prefix(b"{\"added\":2}\n").unwrap().to_vec());
        tickets.push(t);
        log.extend(WRITE);
    }
    let mut a = Agent::open(None).unwrap();
    let manifest = a.request(&json!([64, 117, tickets])).unwrap();
    let all = a
        .request(&json!([64, 120, manifest, [142, q], 8192]))
        .unwrap();
    let (args, wire) = recover(&all, &log, 8192);
    assert_eq!(wire.len(), 4 + 30 + 3 + 8);
    assert_eq!(args[7], "36");
    assert_eq!(read(&d.0, &args, &wire).unwrap(), views.concat());
    let selected = a
        .request(&json!([64, 121, manifest, [142, q], [-1], 8192]))
        .unwrap();
    let (mut args, wire) = recover(&selected, &log, 8192);
    assert_eq!(read(&d.0, &args, &wire).unwrap(), views[2]);
    args[7] = "12".into();
    assert!(read(&d.0, &args, &wire).is_err());
}
