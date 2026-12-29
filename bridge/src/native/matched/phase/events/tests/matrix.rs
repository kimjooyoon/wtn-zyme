use super::resume::{read, recover};
use super::*;
use serde_json::Value;
const SEED: &[u8] = b"deposit p 200\noffer c7 p 50\noffer c3 p 20\ncancel c3 p\n";
const DATA: &[u8] = b"deposit p 30\nday\n";
fn spec() -> Value {
    json!([[1, 2, 5, 3], [[1, 3], [3, 1, 2], [1, 3]]])
}
fn pin(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}
fn view(log: &[u8], day: u64) -> Vec<u8> {
    let rows = json!([[3, 3, 3], [0, 0, 3], [3, 3, 3]]);
    let data = json!({"columns":["missing","cancelled","offered"],"day":day,"revision":pin(log),"rows":rows});
    format!("{data}\n").into_bytes()
}

fn submit(d: &Path, words: &[String], raw: &[u8]) -> R<Vec<u8>> {
    let mut out = vec![];
    let result = Host::commit_matrix(d, words, raw, &mut out);
    assert!(result.is_ok() || out.is_empty());
    result.and_then(|ok| ok.then_some(out).ok_or((26, 0)))
}

#[test]
fn matrix_refuses_every_unapproved_dimension_before_append() {
    let dir = Scratch::new();
    let file = dir.0.join("market.deals");
    fs::write(&file, SEED).unwrap();
    let (words, f, _) = windows::prepare(136, SEED, spec());
    assert_eq!(words[7..], ["1", "9", "36", "1152"]);
    for (i, word) in [
        (0, "01".repeat(32)),
        (1, "00".repeat(32)),
        (2, "00".repeat(32)),
        (3, "1".into()),
        (4, "1".into()),
        (5, "1".into()),
        (6, "2".into()),
        (7, "2".into()),
        (8, "8".into()),
        (9, "35".into()),
        (10, "1151".into()),
    ] {
        let mut bad = words.clone();
        bad[i] = word;
        assert!(submit(&dir.0, &bad, &f).is_err(), "{i}");
    }
    for i in 0..f.len() {
        let mut bad = f.clone();
        bad[i] ^= 1;
        assert!(submit(&dir.0, &words, &bad).is_err());
        assert!(submit(&dir.0, &words, &f[..i]).is_err());
    }
    let mut bad = f.clone();
    bad[6..8].fill(0);
    let mut forged = words.clone();
    forged[1] = hex::encode(post::seal(136, &revision(&words[0]).unwrap(), &bad));
    assert!(submit(&dir.0, &forged, &bad).is_err());
    assert!(Host::commit_window_program(&dir.0, &words, &f[..], vec![]).is_err());
    assert!(Host::commit_windows(&dir.0, &words, &f[..], vec![]).is_err());
    assert_eq!(fs::read(file).unwrap(), SEED);
}

#[test]
fn matrix_racing_identical_grants_yield_only_one_post_revision() {
    let d = Scratch::new();
    let file = d.0.join("market.deals");
    fs::write(&file, SEED).unwrap();
    let (words, f, _) = windows::prepare(136, SEED, spec());
    let barrier = std::sync::Barrier::new(2);
    let run = || {
        barrier.wait();
        submit(&d.0, &words, &f)
    };
    let (a, b) = std::thread::scope(|s| {
        let peer = s.spawn(run);
        (run(), peer.join().unwrap())
    });
    let (ok, no) = if a.is_ok() { (a, b) } else { (b, a) };
    assert_eq!(no.unwrap_err().0, 19);
    let log = [SEED, DATA].concat();
    assert_eq!(fs::read(file).unwrap(), log);
    assert_eq!(
        ok.unwrap(),
        [&b"{\"added\":2}\n"[..], &view(&log, 1)].concat()
    );
}

#[test]
fn matrix_failure_rolls_back_prior_valid_statement_and_withholds_view() {
    let d = Scratch::new();
    let file = d.0.join("market.deals");
    fs::write(&file, SEED).unwrap();
    let (mut words, mut raw, _) = windows::prepare(136, SEED, spec());
    let bad = b"deposit p 30\ncancel c3 p\n";
    raw.truncate(raw.len() - DATA.len());
    raw.extend(bad);
    words[1] = hex::encode(post::seal(136, &revision(&words[0]).unwrap(), &raw));
    words[2] = pin(bad);
    words[3] = "524287".into();
    words[5] = bad.len().to_string();
    assert_eq!(submit(&d.0, &words, &raw), Err((26, 2)));
    assert_eq!(fs::read(&file).unwrap(), SEED);
}

#[test]
fn matrix_interruption_replays_original_revision_after_later_changes() {
    let dir = Scratch::new();
    let file = dir.0.join("market.deals");
    fs::write(&file, SEED).unwrap();
    let mut agent = Agent::open(None).unwrap();
    let (args, frame, ticket) = windows::prepare(136, SEED, spec());
    let plan = agent
        .request(&json!([64, 120, ticket, [136, spec()], 8192]))
        .unwrap();
    let (absent, packet) = recover(&plan, SEED, 4096);
    assert_eq!(read(&dir.0, &absent, &packet).unwrap_err().0, 19);
    assert_eq!(
        Host::commit_matrix(
            &dir.0,
            &args,
            &frame[..],
            Interrupt {
                limit: 1,
                written: 0
            }
        ),
        Err((21, 0))
    );
    let cut = [SEED, DATA].concat();
    assert_eq!(fs::read(&file).unwrap(), cut);
    let log = [&cut[..], b"cancel c7 p\nday\n"].concat();
    fs::write(&file, &log).unwrap();
    let expected = view(&cut, 1);
    let (grant, wire) = recover(&plan, &log, expected.len());
    assert_eq!(read(&dir.0, &grant, &wire).unwrap(), expected);
    for (i, val) in [
        (0, pin(&[])),
        (1, pin(&cut)),
        (3, (expected.len() - 1).to_string()),
        (4, "2".into()),
        (5, "2".into()),
        (6, "8".into()),
        (7, "35".into()),
    ] {
        let mut bad = grant.clone();
        bad[i] = val;
        assert!(read(&dir.0, &bad, &wire).is_err(), "{i}");
    }
    for i in 1..wire.len() {
        let mut bad = wire.clone();
        bad[i] ^= 1;
        assert!(read(&dir.0, &grant, &bad).is_err(), "{i}");
        assert!(read(&dir.0, &grant, &wire[..i]).is_err(), "{i}");
    }
    let mut changed = log.clone();
    changed[10] = b'3';
    fs::write(&file, &changed).unwrap();
    let (other, _) = recover(&plan, &changed, 4096);
    assert!(read(&dir.0, &other, &wire).is_err());
}

#[test]
fn matrix_merged_history_binds_skipped_cuts_and_repeated_selectors() {
    let d = Scratch::new();
    let file = d.0.join("market.deals");
    fs::write(&file, SEED).unwrap();
    let mut log = SEED.to_vec();
    let mut views = vec![];
    let mut selectors = vec![];
    let mut tickets = vec![];
    for op in [136, 131, 136, 136] {
        let form = if op == 136 { spec() } else { json!([[7, 2]]) };
        let (args, frame, ticket) = windows::prepare(op, &log, form.clone());
        let mut reply = vec![];
        if op == 136 {
            reply = submit(&d.0, &args, &frame).unwrap()
        } else {
            assert!(Host::commit_window_program(&d.0, &args, &frame[..], &mut reply).unwrap());
        }
        views.push(reply.strip_prefix(b"{\"added\":2}\n").unwrap().to_vec());
        log.extend_from_slice(DATA);
        selectors.push(json!([op, form]));
        tickets.push(ticket);
    }
    assert_eq!(fs::read(&file).unwrap(), log);
    let mut a = Agent::open(None).unwrap();
    let joined = a.request(&json!([64, 117, tickets])).unwrap();
    let full = a
        .request(&json!([64, 120, joined, selectors, 8192]))
        .unwrap();
    let (grant, raw) = recover(&full, &log, 8192);
    assert_eq!(read(&d.0, &grant, &raw).unwrap(), views.concat());
    assert!(raw.ends_with(&[0, 0]));
    for bad in [false, true] {
        if bad {
            selectors[0][1][0][3] = json!(2)
        }
        let pick = a
            .request(&json!([64, 121, joined, selectors, [1, -1], 8192]))
            .unwrap();
        let (grant, wire) = recover(&pick, &log, 8192);
        let result = read(&d.0, &grant, &wire);
        if bad {
            assert_eq!(result.unwrap_err().0, 31)
        } else {
            assert_eq!(result.unwrap(), [&views[1][..], &views[3]].concat())
        }
    }
}
