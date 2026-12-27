use super::super::review::reopen::{Reopened, collect};
use super::{Result, Value, check, hash, json};
mod feedback;
mod frames;
mod refinement;
#[cfg(test)]
mod tests;

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/columns/restart.rs";
pub(in crate::native::duel) const PROOF: (&str, &[u8]) = (
    "proof/ledger/restart.smt2",
    include_bytes!("../../../../../proof/ledger/restart.smt2"),
);
pub(super) const DESIGN: &str = "743918761c54ecda8b14fab40eba2426be09120668699092178129dcc470dddf";
pub(super) const RESIDENT: &str =
    "941f591612a08557b54ea15adb67bc7ac583f890b564703afd3e06526667c591";

pub(crate) fn family(f: &str) -> bool {
    matches!(f, "wtn-zyme#crash_replay" | "wtn-zyme#feedback_resume")
}

pub(crate) const SOURCES: [&str; 6] = [
    "compiler_only",
    "wtn_replay",
    "wtn_reopen",
    "flow_restore",
    "formal_find",
    "formal_affected",
];

pub(crate) fn source(id: &str, bound: bool) -> usize {
    if !bound {
        return 0;
    }
    match crate::plan::catalog().items.get(id).map(|item| item.family) {
        Some("wtn-zyme#crash_replay") => 2,
        Some("wtn-zyme#feedback_resume") => 3,
        Some("wtn-zyme#feature_index") => 4,
        Some("wtn-zyme#feature_delta") => 5,
        _ => 1,
    }
}

pub(super) fn pages(out: &mut Vec<Value>, s: &Value, discovery: bool) -> Result<()> {
    let mut totals = vec![0; if discovery { 6 } else { 4 }];
    let mut examples = vec![];
    for r in out
        .iter()
        .filter(|r| r[0] == "columns" && r[1] != "summary")
    {
        let kind = source(r[1].as_str().ok_or("restart_id")?, r[2][3][1] != 0);
        *totals.get_mut(kind).ok_or("restart_scope")? += 1;
        if (2..4).contains(&kind) {
            examples.push(json!([
                "restart", r[1], r[6], r[2][2], r[2][3], r[2][7], r[5], r[4]
            ]));
        }
    }
    check(
        if discovery {
            totals == [0, 50, 10, 10, 10, 10]
        } else {
            totals == [20, 50, 10, 10]
        },
        "restart_targets",
    )?;
    let meta = &mut out[0][2];
    meta["wtn_bound"] = json!(totals[1]);
    meta["scope_counts"] = json!([&SOURCES[..totals.len()], totals]);
    meta["fields"][1] = json!("reference_ok");
    meta["fields"][2] = json!("reference_rejected");
    meta["restart"] = json!(["work", "restart"]);
    let reference = &s["reference"];
    let flow = &s["feedback"];
    out.push(json!(["restart","summary",{"targets":examples.len(),"rows":s["rows"],"refused":s["denied"],
        "offsets":s["offsets"],"restore_prefixes":flow["prefixes"],"receipt_reads_per_open":reference["receipts_per_open"],
        "scope":s["scope"],"WTN_timed":false,"power_loss":false,"retry_payment":false,"dispatch":false,"authority":[],"promote":false,
        "source":"/ledger/raw/columns/8","next":["work",["restart","id"]]}]));
    for (key, path) in [
        ("refinement", "refinement"),
        ("revision", "reference/revision"),
        ("reopen", "reference/reopen"),
        ("query", "reference/receipt_query"),
        ("flow", "feedback/flow"),
        ("identity", "feedback/intent"),
        ("inputs", "inputs"),
        ("proof", "proof"),
    ] {
        out.push(json!([
            "restart",
            "summary",
            key,
            s.pointer(&format!("/{path}")).ok_or("restart_reference")?
        ]));
    }
    out.extend(examples);
    Ok(())
}

pub(super) fn push(jobs: &mut Vec<Value>, op: &str, args: Value, want: Value) {
    jobs.push(json!({"op":op,"args":args,"want":want,"valid":true}));
}
pub(super) fn reject(jobs: &mut Vec<Value>, op: &str, args: Value) {
    jobs.push(json!({"op":op,"args":args,"valid":false}));
}
pub(super) fn digest(v: &Value) -> Result<String> {
    Ok(hash(&serde_json::to_vec(v)?))
}

pub(super) fn append(jobs: &mut Vec<Value>) -> Result<Value> {
    let data = collect(&super::super::path("WTN")?)?;
    let begin = jobs.len();
    let cuts = frames::append(jobs, &data)?;
    let feedback = feedback::append(jobs, &data)?;
    let inputs = &jobs[begin..];
    let witness = refinement::prove(inputs, &data)?;
    let mut counts = std::collections::BTreeMap::new();
    let mut denied = 0;
    for v in inputs {
        if v["valid"] == true {
            *counts
                .entry(v["op"].as_str().ok_or("restart_op")?)
                .or_insert(0usize) += 1;
        } else {
            denied += 1;
        }
    }
    check(counts.len() == 20 && denied == 11, "restart_scope")?;
    Ok(
        json!({"v":1,"reference":data.source,"feedback":feedback,"proof":hash(PROOF.1),
        "inputs":hash(&serde_json::to_vec(inputs)?),"refinement":witness,"offsets":cuts,"rows":inputs.len(),"denied":denied,
        "scope":"WTN.tmp.add_snapshot_receipts+synthetic_frame_cuts+Flow.restore",
        "power_loss":false,"WTN_timed":false,"dispatch":false,"promote":false,"authority":[]}),
    )
}

pub(super) fn design(base: &str, s: &Value) -> Result<String> {
    check(
        s["proof"] == hash(PROOF.1)
            && s["dispatch"] == false
            && s["power_loss"] == false
            && s["reference"]["retry_payment"] == false,
        "restart_proof",
    )?;
    digest(&json!(["zyme.columns.4", base, s]))
}

pub(crate) fn evidence(v: &Value) -> Value {
    let s = &v[8];
    json!([
        "restart",
        s["reference"]["revision"],
        s["inputs"],
        s["proof"],
        s["feedback"]["intent"],
        s["reference"]["reopen"]
    ])
}
