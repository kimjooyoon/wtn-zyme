use super::*;
use crate::native::matched::check::Scratch;
use serde_json::json;
use sha2::{Digest, Sha256};
use wtn_zyme::book::phase::seal;

const NORMAL: &str = "grant a0 14\ndeposit a0 50\npay a0 a1 20\nwithdraw a0 4\noffer c63 a0 20\noffer c65 a0 8\ncancel c65 a0\n";

fn scope(low: &str, high: &str) -> Scope {
    Scope::read_claims(&[low.into(), high.into()]).unwrap()
}

fn code(bytes: &[u8], mask: u8) -> Vec<u8> {
    let rev = hex::encode(Sha256::digest(bytes));
    let reply = wtn_zyme::Agent::open(None)
        .unwrap()
        .request(&json!([
            64,
            112,
            rev,
            mask,
            [[63, 1, 4, 32], [65, -1, 3, 4], [63, 2, 2, 7]],
            256
        ]))
        .unwrap();
    hex::decode(reply[5].as_str().unwrap()).unwrap()
}

#[test]
fn both_routes_are_exact_for_every_mask_including_non_numeric_and_later_phases() {
    let root = Scratch::new();
    let file = root.0.join("market.deals");
    for (rows, expected) in [
        ("", true),
        (NORMAL, true),
        (
            "deposit a0 100\ndeposit a1 500\noffer c63 a0 50\nclaim c63 a1\n",
            false,
        ),
        ("deposit alice 200\noffer c65 alice 30\n", false),
        ("deposit a0 100\noffer c63 a0 20\nday\n", false),
    ] {
        fs::write(&file, rows).unwrap();
        for mask in 1..=7 {
            let frame = code(rows.as_bytes(), mask);
            let plan = Plan::open(&frame, &seal(&frame)).unwrap();
            let mut host = Host::access(&root.0, scope("63", "66"), false).unwrap();
            let (want, _) = host.phase_answer(&plan, false).unwrap();
            assert_eq!(
                host.phase_answer(&plan, true).unwrap(),
                (want.clone(), expected)
            );
            let mut buf = vec![];
            Host::phase_snapshot(
                &root.0,
                scope("63", "66"),
                true,
                seal(&frame),
                &frame[..],
                &mut buf,
            )
            .unwrap();
            assert_eq!(buf, want);
        }
        assert_eq!(fs::read_to_string(&file).unwrap(), rows);
    }
}

#[test]
fn no_partial_output_or_implicit_read_on_denial() {
    let root = Scratch::new();
    let file = root.0.join("market.deals");
    let frame = code(NORMAL.as_bytes(), 1);
    let tag = seal(&frame);
    let mut out = vec![];
    let mut read = |grant: Scope, pin: Revision, wire: &[u8]| {
        Host::phase_snapshot(&root.0, grant, true, pin, wire, &mut out)
            .unwrap_err()
            .0
    };
    for (lo, hi) in [("64", "66"), ("63", "65")] {
        assert_eq!(read(scope(lo, hi), tag, &frame), 18);
    }
    assert_eq!(read(scope("63", "66"), [0; 32], &frame), 31);
    for n in 0..frame.len() {
        assert!(matches!(read(scope("63", "66"), tag, &frame[..n]), 27 | 31));
    }
    assert!(!file.exists());
    for (rows, expected) in [
        ("deposit a1 500\n", 19),
        ("day\n", 19),
        ("deposit a0 10\noffer c63 a0 20\n", 10),
        ("deposit a0 50\noffer c63 a0 25\noffer c63 a0 25\n", 10),
        ("deposit a0 10", 10),
    ] {
        fs::write(&file, rows).unwrap();
        assert_eq!(read(scope("63", "66"), tag, &frame), expected);
        assert_eq!(fs::read_to_string(&file).unwrap(), rows);
    }
    fs::write(&file, NORMAL).unwrap();
    fs::hard_link(&file, root.0.join("second")).unwrap();
    assert_eq!(read(scope("63", "66"), tag, &frame), 18);
    assert!(out.is_empty());
}

#[test]
fn current_revision_is_rechecked_across_a_retained_host() {
    let root = Scratch::new();
    let file = root.0.join("market.deals");
    fs::write(&file, NORMAL).unwrap();
    let mut host = Host::access(&root.0, scope("63", "66"), false).unwrap();
    let frame = code(NORMAL.as_bytes(), 1);
    let plan = Plan::open(&frame, &seal(&frame)).unwrap();
    let before = host.phase_answer(&plan, true).unwrap();
    fs::write(&file, format!("{NORMAL}cancel c63 a0\n")).unwrap();
    assert_eq!(host.phase_answer(&plan, true), Err((19, 0)));
    let next = code(&fs::read(&file).unwrap(), 1);
    let next = Plan::open(&next, &seal(&next)).unwrap();
    let after = host.phase_answer(&next, true).unwrap();
    assert_ne!(after.0, before.0);
    assert_eq!(host.phase_answer(&next, false).unwrap().0, after.0);
    fs::rename(&file, root.0.join("first")).unwrap();
    fs::write(&file, NORMAL).unwrap();
    assert_eq!(host.phase_answer(&plan, true), Err((18, 0)));
}
