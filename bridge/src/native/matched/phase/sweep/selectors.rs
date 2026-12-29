use super::*;
use crate::native::matched::check::Scratch;
use sha2::{Digest, Sha256};
use wtn_zyme::book::phase;

fn digest(body: &[u8]) -> String {
    hex::encode(Sha256::digest(body))
}
fn run(op: &str, root: &Path, args: &[String], data: &[u8]) -> R<Vec<u8>> {
    let mut out = vec![];
    let status = Host::phase_sweep(op, root, args, data, &mut out);
    if status.is_err() {
        assert!(out.is_empty())
    }
    status.map(|_| out)
}

#[test]
fn masks_duplicates_budget_and_stale_revision_preserve_the_actual_ledger() {
    for body in [
        "deposit a0 90\noffer c1 a0 10\noffer c3 a0 10\ncancel c3 a0\n",
        "deposit a0 90\ndeposit a1 40\noffer c1 a0 10\nclaim c1 a1\nday\n",
    ] {
        let dir = Scratch::new();
        let file = dir.0.join("market.deals");
        fs::write(&file, body).unwrap();
        let rev = digest(body.as_bytes());
        let pin = revision(&rev).unwrap();
        let mut host = Host::access(
            &dir.0,
            Scope::read_claims(&["0".into(), "5".into()]).unwrap(),
            false,
        )
        .unwrap();
        let (doc, _) = host.store.read_versioned().unwrap();
        for (sel, expected_code) in [("c3 c0 c1 c1 c3", 141), ("c3 c3 c2 c2 c1 c1 c0 c0", 112)] {
            let text = format!("phase_counts {sel}\nphases {sel}\nphase_runs {sel}\n");
            let raw = text.as_bytes();
            let args = vec![
                rev.clone(),
                digest(raw),
                "0".into(),
                "3".into(),
                (sel.split(' ').count() * 3).to_string(),
                "4096".into(),
            ];
            let found = run("140", &dir.0, &args, raw).unwrap();
            let ids: Vec<u16> = sel.split(' ').map(|s| s[1..].parse().unwrap()).collect();
            let want = wtn_zyme::Agent::open(None)
                .unwrap()
                .request(&serde_json::json!([64, 112, rev, 7, [123, ids], 65536]))
                .unwrap();
            let bytes = hex::decode(want[5].as_str().unwrap()).unwrap();
            let plan = phase::Plan::open(&bytes, &phase::seal(&bytes)).unwrap();
            assert_eq!(found, plan.render(doc.day, lookup(doc)).unwrap());
            let mut changed = args.clone();
            changed[5] = found.len().to_string();
            assert_eq!(run("140", &dir.0, &changed, raw).unwrap(), found);
            changed[5] = (found.len() - 1).to_string();
            assert_eq!(run("140", &dir.0, &changed, raw).unwrap_err().0, 4);
            for (k, v, e) in [
                (0, "11".repeat(32), 19),
                (1, "22".repeat(32), 31),
                (2, "1".into(), 18),
                (3, "2".into(), 18),
                (4, (ids.len() * 3 - 1).to_string(), 18),
                (5, "00".into(), 27),
            ] {
                let mut bad = args.clone();
                bad[k] = v;
                assert_eq!(run("140", &dir.0, &bad, raw).unwrap_err().0, e);
            }
            let (seal, frame) = source::compile(&pin, raw)
                .unwrap()
                .release(&revision(&args[1]).unwrap())
                .unwrap();
            assert_eq!(frame[0], expected_code);
            let mut grant = args[1..].to_vec();
            assert!(run("141", &dir.0, &grant, &frame).is_err());
            grant[0] = hex::encode(seal);
            if expected_code == 141 {
                assert_eq!(run("141", &dir.0, &grant, &frame).unwrap(), found);
                grant[3] = (ids.len() * 3 - 1).to_string();
                assert_eq!(run("141", &dir.0, &grant, &frame).unwrap_err().0, 18);
                grant[3] = args[4].clone();
                grant[4] = (found.len() - 1).to_string();
                assert_eq!(run("141", &dir.0, &grant, &frame).unwrap_err().0, 4);
            } else {
                assert!(run("141", &dir.0, &grant, &frame).is_err());
            }
            let mut rebased = args.clone();
            rebased[1] = grant[0].clone();
            assert!(run("140", &dir.0, &rebased, raw).is_err());
            assert_eq!(fs::read(&file).unwrap(), body.as_bytes());
        }
    }
}

#[test]
fn no_access_before_approval_or_on_partial_commands() {
    let dir = Scratch::new();
    let mut args = vec![
        "00".repeat(32),
        "00".repeat(32),
        "0".into(),
        "2".into(),
        "4".into(),
        "256".into(),
    ];
    let src = b"phases c0 c2\nphase_runs c0 c2\n";
    assert_eq!(run("140", &dir.0, &args, src).unwrap_err().0, 31);
    args[1] = digest(src);
    for n in 0..src.len() {
        assert!(run("140", &dir.0, &args, &src[..n]).is_err())
    }
    args[4] = "3".into();
    assert_eq!(run("140", &dir.0, &args, src).unwrap_err().0, 18);
    assert!(!dir.0.join("market.deals").exists());
}
