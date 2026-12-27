use super::super::Row;
use super::{Path, Result, Value, check, hash, json, market, paired};
mod fixture;

pub(crate) const IDS: [&str; 6] = [
    "wtn-zyme#recovery_step.receipt_revision_join",
    "wtn-zyme#recovery_step.receipt_position_expansion",
    "wtn-zyme#recovery_step.payment_term_reconciliation",
    "wtn-zyme#recovery_step.post_payment_error_split",
    "wtn-zyme#recovery_step.recovery_replay_guard",
    "wtn-zyme#recovery_step.recovery_quarantine",
];
pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/review/close.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/Close.smt2",
    include_bytes!("../../../../../proof/ledger/Close.smt2"),
);

pub(in super::super) fn collect(meter: &Path, wt: &Path) -> Result<Value> {
    let image = market::paid();
    let mut trials = Vec::with_capacity(IDS.len());
    for i in 0..IDS.len() {
        let case = fixture::make(i)?;
        let rows = paired::measure(meter, wt, &image, &case.input, |v, arm, cost| {
            case.verify(v, arm, cost)
        })?;
        trials.push((case.spec, rows));
    }
    Ok(json!([hash(PROOF.1), trials]))
}

pub(in super::super) fn verify(raw: &Value) -> Result<Vec<Vec<Row>>> {
    let [proof, traces] = raw.as_array().ok_or("close_shape")?.as_slice() else {
        return Err("close_shape".into());
    };
    check(*proof == hash(PROOF.1), "close_proof")?;
    let traces = traces
        .as_array()
        .filter(|s| s.len() == IDS.len())
        .ok_or("close_count")?;
    traces
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let [spec, rows] = v.as_array().ok_or("close_trace")?.as_slice() else {
                return Err("close_trace".into());
            };
            check(*spec == fixture::make(i)?.spec, "close_fixture")?;
            paired::reduce(rows)
        })
        .collect()
}

#[test]
fn distinct_queries_raw_pages_ordered_views_and_both_reopen_passes_are_required() -> Result<()> {
    let rows = (0..31)
        .map(|i| (i, i % 2, [[100, 4, 8], [60, 4, 8]]))
        .collect::<Vec<_>>();
    let mut traces = Vec::new();
    for (i, id) in IDS.iter().enumerate() {
        let c = fixture::make(i)?;
        assert_eq!(c.spec[0], *id);
        let passes = if i >= 4 { 2 } else { 1 };
        assert_eq!(c.spec[5][0][0], 96 * passes);
        assert_eq!(c.spec[5][1][0], 8 * passes);
        assert_eq!(c.spec[8], [5, 3, 5, 0, 2, 0][i]);
        for arm in 0..2usize {
            let v = json!([c.spec[5][arm], c.spec[7], c.spec[4], c.spec[10], 110]);
            assert_eq!(c.verify(&v, arm, [120, 100])?, [120, 100, 110]);
            assert!(c.verify(&v, 1 - arm, [120, 100]).is_err());
            for k in 0..5 {
                let mut bad = v.clone();
                bad[k] = json!(0);
                assert!(c.verify(&bad, arm, [120, 100]).is_err());
            }
        }
        traces.push(json!([c.spec, rows]));
    }
    let good = json!([hash(PROOF.1), traces]);
    assert_eq!(verify(&good)?.len(), IDS.len());
    for p in [
        "/0",
        "/1/1/0/3",
        "/1/2/0/4",
        "/1/4/0/5/0/0",
        "/1/3/0/6",
        "/1/0/0/7",
        "/1/5/0/9",
        "/1/2/1/9/1",
    ] {
        let mut bad = good.clone();
        *bad.pointer_mut(p).unwrap() = json!(0);
        assert!(verify(&bad).is_err(), "{p}");
    }
    let mut swap = good;
    swap[1].as_array_mut().unwrap().swap(4, 5);
    assert!(verify(&swap).is_err());
    Ok(())
}
