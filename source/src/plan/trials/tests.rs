use super::*;
use duel::{GATHER_ID as B, REVIEW_ID as A, TRIAL_FILE};
const TEST: &str = "wtn-zyme/tests/capabilities/reconnect.rs";
const OTHER: &str = "wtn-zyme#feature_index.symbol_origin";

fn graph() -> Value {
    json!({"files":{(TEST):[],(TRIAL_FILE):[]},"edges":[[A,"test",TEST],[B,"test",TEST],[OTHER,"test",TEST]]})
}

fn plan() -> Value {
    json!({"current":[A,B,"wtn#reconcile","wtn#approved_route","wtn#purchase_receipts",
        "deals#committed","deals#replay_ledger_round","wtn-zyme#revision_cas",
        OTHER,"wtn-zyme#source_graph","formal#find","wtn-zyme#find"]})
}

fn samples() -> Vec<Trial> {
    [A, B]
        .into_iter()
        .map(|id| Trial {
            batch: pairs::sample(id, TEST),
            detail: json!({}),
            blocked: Vec::new(),
        })
        .collect()
}

#[test]
fn automatic_success_is_reachable_only_for_registered_live_work() -> Result<()> {
    let ok = assessed(&plan(), &graph(), None, samples())?;
    assert_eq!(ok["done"], 2);
    assert_eq!(ok["trials"][A]["hold"], Value::Null);
    assert_eq!(ok["trials"][A]["subject"], ok["effects"][A]["subject"]);
    assert_eq!(ok["trials"][B]["pairs"], 31);
    let mut missing = plan();
    missing["current"]
        .as_array_mut()
        .unwrap()
        .retain(|v| v != "wtn-zyme#revision_cas");
    let out = assessed(&missing, &graph(), None, samples())?;
    assert_eq!(out["done"], 1);
    assert_eq!(out["trials"][B]["hold"], "dependency");
    let mut g = graph();
    g["edges"].as_array_mut().unwrap().remove(0);
    assert!(assessed(&plan(), &g, None, samples()).is_err());
    Ok(())
}

#[test]
fn unstable_samples_and_masked_head_regressions_remain_discoverable() -> Result<()> {
    let mut data = samples();
    data[0].batch[7][13][3][2] = json!(104);
    data[1].blocked.push(json!([1, ["peak_bytes_regression"]]));
    let gate = assessed(&plan(), &graph(), None, data)?;
    assert_eq!(gate["done"], 0);
    assert_eq!(gate["rejected"], json!({}));
    assert_eq!(gate["trials"][A]["hold"], "inconclusive");
    assert_eq!(gate["trials"][A]["error_bp"], 400);
    assert_eq!(gate["trials"][B]["hold"], "head_control");
    let mut g = Graph::default();
    bind_trials(&mut g, &gate, "evidence/1")?;
    assert_eq!(g.work_rows(&json!("trials")).unwrap().len(), 2);
    let rows = g.worth(&json!(A)).unwrap();
    assert!(
        rows.iter()
            .any(|r| r[0] == "trial" && r[2] == "inconclusive")
    );
    assert!(rows.iter().any(|r| r == &json!(["observed", null])));
    let node = format!("trial/{}", gate["trials"][A]["subject"].as_str().unwrap());
    assert!(
        g.data
            .edges
            .contains(&(A.into(), "trial".into(), node.clone()))
    );
    assert!(
        g.data
            .edges
            .contains(&(node, "observed_on".into(), "evidence/1".into()))
    );
    Ok(())
}

#[test]
fn unrelated_bad_claims_still_fail_and_managed_rows_cannot_be_substituted() -> Result<()> {
    let mut claim = pairs::sample(OTHER, TEST);
    claim[7][7][4][4] = json!(3);
    let manual = pairs::reduce(&json!([claim]))?;
    let out = assessed(&plan(), &graph(), Some(&manual), samples())?;
    assert_eq!(out["rejected"][OTHER], "regression");
    for id in [A, B] {
        let spoofed = pairs::reduce(&json!([pairs::sample(id, TEST)]))?;
        assert!(assessed(&plan(), &graph(), Some(&spoofed), samples()).is_err());
        assert!(assessed(&plan(), &graph(), Some(&spoofed), Vec::new()).is_err());
    }
    let mut bad = samples();
    bad.swap(0, 1);
    assert!(assessed(&plan(), &graph(), None, bad).is_err());
    let mut legacy = graph();
    legacy["files"].as_object_mut().unwrap().remove(TRIAL_FILE);
    assert!(assessed(&plan(), &legacy, None, samples()).is_err());
    assert!(
        assessed(&plan(), &legacy, None, Vec::new())?
            .get("trials")
            .is_none()
    );
    Ok(())
}
