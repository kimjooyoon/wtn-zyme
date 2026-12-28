use super::resume::{read, recover};
use super::windows::prepare;
use super::*;
use serde_json::Value;

fn submit(root: &Path, args: &[String], frame: &[u8]) -> R<(bool, Vec<u8>)> {
    let mut out = vec![];
    let result = Host::commit_window_program(root, args, frame, &mut out);
    assert!(result.is_ok() || out.is_empty());
    result.map(|ok| (ok, out))
}

fn ticket(t: &Value, op: u8, rows: &Value) -> Value {
    Agent::open(None)
        .unwrap()
        .request(&json!([64, 120, t, [op, rows], 16384]))
        .unwrap()
}

#[test]
fn binary_selector_uses_no_inherited_approval_and_rejects_before_touching_the_file() {
    let d = Scratch::new();
    let ranges = json!([[0, 1, 0, 1024]]);
    let (args, f, t) = prepare(131, b"", ranges.clone());
    let (old, g, u) = prepare(128, b"", ranges);
    assert_eq!(g.len() - f.len(), 4126);
    assert_eq!(u16::from_le_bytes([f[2], f[3]]), 8);
    assert_eq!(args[2..], old[2..]);
    assert_ne!(args[1], old[1]);
    assert_ne!(t[2], u[2]);
    assert_eq!(submit(&d.0, &old, &f).unwrap_err().0, 31);
    assert_eq!(submit(&d.0, &old, &g).unwrap_err().0, 4);
    let (short, legacy, _) = prepare(128, b"", json!([[0, 1]]));
    assert_eq!(submit(&d.0, &short, &legacy).unwrap_err().0, 9);
    assert_eq!(
        Host::commit_windows(&d.0, &args, &f[..], vec![])
            .unwrap_err()
            .0,
        9
    );
    for (i, word) in [
        (0, "ab".repeat(32)),
        (1, "00".repeat(32)),
        (2, "00".repeat(32)),
        (3, "1".into()),
        (4, "1".into()),
        (5, "1".into()),
        (6, "2".into()),
        (7, "1".into()),
        (9, "1023".into()),
        (10, "393215".into()),
    ] {
        let mut bad = args.clone();
        bad[i] = word;
        assert!(submit(&d.0, &bad, &f).is_err());
    }
    for i in 0..f.len() {
        let mut bad = f.clone();
        bad[i] ^= 1;
        assert!(submit(&d.0, &args, &bad).is_err());
        assert!(submit(&d.0, &args, &f[..i]).is_err());
    }
    for tokens in [
        vec![],
        vec![0; 12],
        vec![0, 0, 0, 128, 0, 0, 2, 0],
        vec![0, 0, 0, 128, 0, 0, 1, 4],
        vec![255, 255, 1, 0],
        vec![1; 4097],
    ] {
        let mut bad = vec![131, 1];
        bad.extend((tokens.len() as u16).to_le_bytes());
        bad.extend(tokens);
        bad.extend(&f[12..]);
        let mut grant = args.clone();
        grant[1] = hex::encode(post::seal(131, &revision(&grant[0]).unwrap(), &bad));
        assert!(submit(&d.0, &grant, &bad).is_err());
    }
    assert!(!d.0.join("market.deals").exists());
}

#[test]
fn lost_program_ack_can_only_replay_the_bound_ranges_and_predecessor() {
    let seed = b"deposit p 100\noffer c7 p 40\n";
    for rows in [
        json!([[7, 1], [0, 9, 0, 4]]),
        json!([[0, 2, 2, 5]]),
        json!([[7, 1], [0, 9]]),
        json!([[65535, 1, -65535, 2], [0, 16, 0, 3]]),
        json!([[0, 1], [1, 2]].repeat(512)),
    ] {
        let d = Scratch::new();
        let path = d.0.join("market.deals");
        fs::write(&path, seed).unwrap();
        let (args, frame, t) = prepare(131, seed, rows.clone());
        let (old, g, old_t) = prepare(128, seed, rows.clone());
        let other = Scratch::new();
        fs::write(other.0.join("market.deals"), seed).unwrap();
        let mut baseline = vec![];
        assert!(Host::commit_windows(&other.0, &old, &g[..], &mut baseline).unwrap());
        let expected = baseline.splitn(2, |c| *c == 10).nth(1).unwrap();
        let plan = ticket(&t, 131, &rows);
        let (empty, p) = recover(&plan, seed, 1 << 20);
        assert_eq!(p[14], 131);
        assert_eq!(read(&d.0, &empty, &p).unwrap_err().0, 19);
        assert_eq!(
            Host::commit_window_program(
                &d.0,
                &args,
                &frame[..],
                Interrupt {
                    limit: 1,
                    written: 0
                }
            ),
            Err((21, 0))
        );
        let mut log = fs::read(&path).unwrap();
        assert_eq!(log, fs::read(other.0.join("market.deals")).unwrap());
        assert_eq!(submit(&d.0, &args, &frame).unwrap_err().0, 19);
        assert_eq!(fs::read(&path).unwrap(), log);
        log.extend(b"cancel c7 p\nday\n");
        fs::write(&path, &log).unwrap();
        let (grant, _) = recover(&plan, &log, expected.len());
        assert_eq!(read(&d.0, &grant, &p).unwrap(), expected);
        assert_eq!(recovery::query(&d.0, &t, 4096).unwrap()[2], json!([2]));
        for bad in [ticket(&t, 128, &rows), ticket(&old_t, 131, &rows)] {
            let (words, mixed) = recover(&bad, &log, 1 << 20);
            assert_eq!(read(&d.0, &words, &mixed).unwrap_err().0, 31);
        }
        let mut small = grant.clone();
        small[7] = (plan[3][1].as_u64().unwrap() - 1).to_string();
        assert_eq!(read(&d.0, &small, &p).unwrap_err().0, 18);
    }
}

#[test]
fn old_and_new_writers_on_one_revision_cannot_both_win() {
    let d = Scratch::new();
    let file = d.0.join("market.deals");
    fs::write(&file, b"").unwrap();
    let rows = json!([[0, 8, 0, 12]]);
    let (old, g, _) = prepare(128, b"", rows.clone());
    let (new, f, _) = prepare(131, b"", rows);
    let barrier = std::sync::Barrier::new(2);
    let run = |legacy: bool| {
        let mut answer = vec![];
        barrier.wait();
        let result = if legacy {
            Host::commit_windows(&d.0, &old, &g[..], &mut answer)
        } else {
            Host::commit_window_program(&d.0, &new, &f[..], &mut answer)
        };
        (result, answer)
    };
    let (a, b) = std::thread::scope(|s| {
        let t = s.spawn(|| run(true));
        let b = run(false);
        (t.join().unwrap(), b)
    });
    let (won, lost) = if a.0 == Ok(true) { (a, b) } else { (b, a) };
    assert_eq!(won.0, Ok(true));
    assert_eq!(won.1.iter().filter(|&&x| x == 10).count(), 13);
    assert_eq!(lost, (Err((19, 0)), vec![]));
    assert_eq!(fs::read(file).unwrap(), b"deposit p 30\nday\n");
}
