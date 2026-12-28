use super::*;
pub(crate) const FILE: &str =
    "wtn-zyme/source/src/native/duel/phase/events/recovery/history/resume.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/event_resume.smt2",
    include_bytes!("../../../../../../../../proof/ledger/event_resume.smt2"),
);
pub(crate) const KEY: &str = "event_resume";
pub(in crate::native) const ARM: Series = Series {
    op: OP,
    key: KEY,
    proof: PROOF,
    design: "77fc0a32febaa539f7d0adebac440cbf87396abe8f472317c1791b7b0061767c",
    slot: 7,
};
pub(crate) const LINKS: [(&str, &str); 3] = [
    ("wtn-zyme#event_resume", FILE),
    ("wtn-zyme#wtn_window_history", FILE),
    ("wtn-zyme#event_resume_costs", FILE),
];
pub(crate) const PATHS: [&str; 6] = [
    "source/src/native/duel/phase/events/recovery/history/resume.rs",
    PROOF.0,
    "src/book/fused/history/resume.rs",
    "bridge/src/native/matched/phase/events/tests/resume.rs",
    "src/agent/context/calls/policy/tranche/phase/resume.rs",
    "tests/capabilities/event_resume.rs",
];

type Inputs = (Value, Vec<Vec<u8>>, Option<usize>);
pub(super) fn inputs(ordinals: &[usize], n: usize) -> Result<Inputs> {
    check(
        ordinals.len() == n && ordinals.windows(2).all(|pair| pair[0] < pair[1]),
        "resume_index",
    )?;
    let mut selectors = Vec::with_capacity(n);
    let mut queries = Vec::with_capacity(n);
    let mut positions = 0;
    for &i in ordinals {
        let ranges = windows::control(i);
        let q = windows::queries(ranges)?;
        positions += q.iter().filter(|&&b| b == b' ').count();
        selectors.push(json!([128, ranges]));
        queries.push(q);
    }
    Ok((Value::Array(selectors), queries, Some(positions)))
}

#[test]
fn resumed_windows_do_not_reuse_classic_approvals_or_samples() -> Result<()> {
    let mut log = windows::Log::default();
    let (control, classic) = corpus::exercise(None, Some(&mut log))?;
    let records = &log.recovered.0;
    assert_eq!(records.len(), 6);
    assert_eq!(records.len(), classic.0.len());
    let mut count = 0;
    for (i, case) in records.iter().enumerate() {
        let old = &classic.0[i];
        assert_eq!(case.ledger, old.ledger);
        let t = Trial::new(case, ARM, i)?;
        let spec = t.spec();
        assert_eq!(spec[0], hash(&case.ledger));
        assert_eq!(spec[1], case.joined.key);
        assert_ne!(spec[1], old.joined.key);
        assert_eq!(t.ends.len(), case.windows.len());
        count += t.ends.len();
        for other in [FULL, PICK] {
            assert!(Trial::new(case, other, i).is_err());
        }
        assert!(Trial::new(old, ARM, i).is_err());
    }
    assert_eq!(count, 48);
    assert_eq!(control[1], count);
    for invalid in [[1, 1], [2, 1]] {
        assert!(inputs(&invalid, 2).is_err());
    }
    assert!(inputs(&[1], 2).is_err());
    Ok(())
}
