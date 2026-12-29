use super::*;
use wtn_zyme::book::fused::history::{
    WIRE,
    join::{OP as HOST, Program},
};
pub(crate) const FILE: &str =
    "wtn-zyme/source/src/native/duel/phase/events/recovery/history/join.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/history_join.smt2",
    include_bytes!("../../../../../../../../proof/ledger/history_join.smt2"),
);
pub(crate) const KEY: &str = "history_join";
pub(in crate::native) const ARM: Series = Series {
    op: HOST,
    key: KEY,
    proof: PROOF,
    design: "3abdca0b9030f8142dcb8969740f1852e4d39f91107c85c61bff0e829622ea02",
    slot: 13,
};
pub(crate) const LINKS: [(&str, &str); 3] = [
    ("wtn-zyme#history_join", FILE),
    ("wtn-zyme#wtn_history_join", FILE),
    ("wtn-zyme#history_join_costs", FILE),
];
pub(crate) const PATHS: [&str; 7] = [
    "source/src/native/duel/phase/events/recovery/history/join.rs",
    PROOF.0,
    "source/src/native/duel/phase/events/recovery/history/scope.rs",
    super::scope::PROOF.0,
    "src/book/fused/history/join.rs",
    "bridge/src/native/matched/phase/events/tests/snapshot/join.rs",
    "tests/capabilities/phase/join.rs",
];

pub(super) fn archive(a: &mut Agent, c: &Case, selectors: &Value) -> Result<Vec<u8>> {
    let mut bytes = vec![];
    for (i, s) in c.singles.iter().enumerate() {
        let plan: Value = serde_json::from_slice(&s.plan)?;
        let ticket = json!([64, 117, s.key, plan, false]);
        let mut read = a
            .request(&json!([64, OP, ticket, selectors[i], 2 * WIRE]))
            .map_err(|_| "join_single")?;
        let frame = hex::decode(read[4].take().as_str().ok_or("join_frame")?)?;
        serde_json::to_writer(
            &mut bytes,
            &json!([64, 129, ticket, read, read[3][1], false]),
        )?;
        bytes.push(10);
        bytes.extend(frame);
    }
    Ok(bytes)
}
pub(super) fn release(input: &[u8], n: usize, expected: &str) -> Result<Vec<u8>> {
    let key = hex::decode(expected)?.try_into().map_err(|_| "join_key")?;
    Program::read(n, input)
        .and_then(|p| p.release(&key, WIRE))
        .map_err(|e| format!("join_release/{e:?}").into())
}

#[test]
fn joined_archives_share_the_grant_but_never_the_cost_evidence_of_a_prepared_read() -> Result<()> {
    let mut log = windows::Log::default();
    corpus::exercise(None, Some(&mut log))?;
    let expected: [(usize, &str); 6] = [
        (
            1023,
            "72ee06564b230cab9572f6705ee2be36966823047636b97ea923934c80ac1a4f",
        ),
        (
            1716,
            "40ab3e2efde12f2bbecae78fc1e1749d3aff1917451d82d1491af2cd811e7820",
        ),
        (
            1386,
            "1467522da71c0e281ceb400d7b2318b32d6b44cdb6ae037f29398a5d857b6a35",
        ),
        (
            1650,
            "8363bd907ee053f42f3ffbcfcfe091c397947c118c7430d5933d19d248d69c42",
        ),
        (
            1254,
            "70cd292cb25aed88c57b1ecc12fadb2876e7b1398755b76ef17caa764b76c963",
        ),
        (
            3837,
            "d975add11c3b35b7fc7173a1ed509072dfc7451dbaa5ac1b0bd1c34e6d5daeb2",
        ),
    ];

    let mut direct = vec![];
    let mut archive_rows = vec![];
    let mut windows = 0;
    for (i, c) in log.recovered.0.iter().enumerate() {
        let on_disk = Trial::new(c, ARM, i)?.spec();
        let native = Trial::new(c, resume::ARM, i)?.spec();
        let (len, digest) = expected[i];
        direct.push(json!([native, len, digest]));
        archive_rows.push(json!([on_disk, len, digest]));
        assert_eq!(on_disk[1], native[1]);
        assert_ne!(on_disk[3], native[3]);
        assert_eq!(on_disk[5][2], native[4][4]);
        assert_eq!(on_disk[5][1], on_disk[4][4]);
        let n = c.singles.len();
        let input = archive(
            &mut Agent::open(None).unwrap(),
            c,
            &resume::inputs(&c.windows, n)?.0,
        )?;
        let frame = release(&input, n, &c.joined.key)?;
        assert_eq!(hash(&frame), native[3]);
        assert!(release(&input, n - 1, &c.joined.key).is_err());
        assert!(release(&input, n, &c.singles[0].key).is_err());
        assert!(release(&input[..input.len() - 1], n, &c.joined.key).is_err());
        windows += n;
    }
    assert_eq!(windows, 48);
    assert_eq!(seal(&direct)?, resume::ARM.design);
    assert_eq!(seal(&archive_rows)?, ARM.design);
    Ok(())
}
