use super::super::Row;
use super::{Path, Result, Value, cases, check, hash, json, market, paired};
mod fixture;
pub(crate) mod restore;

pub(crate) const IDS: [&str; 3] = [
    "wtn-zyme#recovery_step.recovery_query_selector",
    "wtn-zyme#recovery_step.receipt_scope_match",
    "wtn-zyme#recovery_step.uncertain_action_filter",
];

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/review/flights.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/Flights.smt2",
    include_bytes!("../../../../../proof/ledger/Flights.smt2"),
);

pub(in super::super) fn collect(meter: &Path, wt: &Path) -> Result<Value> {
    let mut traces = Vec::new();
    let image = market::mixed();
    for i in 0..IDS.len() {
        let case = fixture::make(i)?;
        let samples = paired::measure(meter, wt, &image, &case.input, |v, arm, cost| {
            case.verify(v, arm, cost)
        })?;
        traces.push((case.spec, samples));
    }
    Ok(json!([hash(PROOF.1), traces]))
}

pub(in super::super) fn verify(raw: &Value) -> Result<Vec<Vec<Row>>> {
    let [proof, traces] = raw.as_array().ok_or("flight_shape")?.as_slice() else {
        return Err("flight_shape".into());
    };
    check(*proof == hash(PROOF.1), "flight_proof")?;
    let traces = traces
        .as_array()
        .filter(|s| s.len() == IDS.len())
        .ok_or("flight_count")?;
    traces
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let [spec, samples] = v.as_array().ok_or("flight_trace")?.as_slice() else {
                return Err("flight_trace".into());
            };
            check(*spec == fixture::make(i)?.spec, "flight_fixture")?;
            paired::reduce(samples)
        })
        .collect()
}

#[test]
fn distinct_experiments_reject_substitutions_and_missing_reads() -> Result<()> {
    let costs = (0..31)
        .map(|i| (i, i % 2, [[100, 4, 8], [60, 4, 8]]))
        .collect::<Vec<_>>();
    let mut traces = Vec::new();
    for (i, id) in IDS.iter().enumerate() {
        let c = fixture::make(i)?;
        assert_eq!(c.spec[0], *id);
        assert_eq!(c.spec[5][1][0], 9);
        for arm in 0..2usize {
            let v = json!([c.spec[5][arm], c.spec[4], 12]);
            assert_eq!(c.verify(&v, arm, [20, 10])?, [20, 10, 12]);
            assert!(c.verify(&v, 1 - arm, [20, 10]).is_err());
            assert!(c.verify(&json!([v[0], "bad", 12]), arm, [20, 10]).is_err());
        }
        traces.push(json!([c.spec, costs]));
    }
    let good = json!([hash(PROOF.1), traces]);
    assert_eq!(verify(&good)?.len(), 3);
    let mut bad = good.clone();
    bad[1].as_array_mut().unwrap().swap(0, 1);
    assert!(verify(&bad).is_err());
    for path in ["/0", "/1/1/0/3", "/1/1/0/4", "/1/0/0/5/1/0", "/1/2/1/17/1"] {
        let mut bad = good.clone();
        *bad.pointer_mut(path).unwrap() = json!(0);
        assert!(verify(&bad).is_err());
    }
    Ok(())
}
