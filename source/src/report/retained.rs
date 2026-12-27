use super::{Graph, Result, Value, hash, json, require};
use wtn_zyme::checks::retained::{contract, score};

pub(super) const KEYS: [&str; 4] = [
    "wtn-zyme#retained_scope",
    "wtn-zyme#retained_commit",
    "wtn-zyme#wtn_retained",
    "wtn-zyme#retained_costs",
];

pub(super) fn attach(g: &Graph, r: &Value, measured: &mut Vec<String>) -> Result<()> {
    let present = KEYS.map(|id| g.data.nodes.contains(id));
    if !present.contains(&true) {
        return require(r.get("retained").is_none());
    }
    let p = &r["retained"];
    let m = &p["matrix"];
    let proof = &p["proof"];
    require(
        present == [true; 4]
            && g.data.nodes.contains(super::prefix::NAME)
            && p.as_object().is_some_and(|o| o.len() == 5)
            && proof == &contract()["proof"]
            && proof["model"] == hash(include_bytes!("../../../proof/ledger/Retained.smt2"))
            && proof["safety"] == "unsat"
            && proof["counterexamples"] == "sat"
            && m == &contract()["matrix"]
            && m["source"] == r["peer"][2]
            && m["race_winners"] == 1
            && m["output_fault"] == 21
            && m["dispatch"] == false
            && m["retry"] == false
            && p["rejected"] == 16
            && score(&p["samples"]).map_err(|_| "retained")? == p["score"],
    )?;
    measured.extend(KEYS[2..].iter().map(|k| (*k).to_owned()));
    Ok(())
}

pub(crate) fn rows(g: &Graph) -> Vec<Value> {
    let Some(r) = &g.report else {
        return super::rows(g, false);
    };
    let p = &r["retained"];
    if p.is_null() {
        return vec![json!(["unbound", "retained"])];
    }
    let s = &p["score"];
    let mut out = vec![
        json!(["source", r["source"], r["artifacts"][1]]),
        json!(["peer", r["peer"], s["work"], s["pairs"], s["arms"]]),
        json!([
            "stdin_B",
            s["stdin_B"],
            "response_B",
            s["response_B"],
            "1000x",
            s["response_1000x"]
        ]),
        json!([
            "wire_choice",
            s["wire_choice"],
            "serial_choice",
            s["choice"],
            "dispatch",
            false,
            "retry",
            false
        ]),
        json!([
            "serial",
            s["metrics"],
            r["paired"]["fields"],
            "stable",
            "no_loss",
            "gain",
            "1000x"
        ]),
    ];
    for i in 0..3 {
        let row = &s["rows"][i];
        for j in 0..2 {
            out.push(json!([
                row["op"],
                row["mode"],
                j,
                row["before"][j],
                row["after"][j],
                row["stable"][j],
                row["no_loss"][j],
                row["gains"][j],
                row["met_1000x"][j]
            ]));
        }
    }
    let m = &p["matrix"];
    out.push(json!([
        "proof",
        p["proof"]["lemmas"],
        p["proof"]["mutants"],
        m["rejected"],
        p["rejected"],
        p["proof"]["model"]
    ]));
    out.push(json!([
        "race_winners",
        m["race_winners"],
        "output_fault",
        m["output_fault"],
        "next",
        "reconcile"
    ]));
    out
}
