use super::{
    Result, Value, check, hash, json,
    octets::retained::positions::{Page, collect},
};

mod proof;
mod usage;

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/columns/bindings.rs";
pub(in crate::native::duel) const PROOF: (&str, &[u8]) = (
    "proof/ledger/positions.smt2",
    include_bytes!("../../../../../proof/ledger/positions.smt2"),
);

fn push(jobs: &mut Vec<Value>, op: &str, args: Value, want: Value) {
    jobs.push(json!({"op":op,"args":args,"want":want,"valid":true}));
}

pub(super) fn append(jobs: &mut Vec<Value>) -> Result<Value> {
    let (source, pages) = collect()?;
    let start = jobs.len();
    for p in &pages {
        proof::add(jobs, p)?;
        usage::add(jobs, p);
    }
    let extra = &jobs[start..];
    let mut counts = std::collections::BTreeMap::new();
    for item in extra {
        *counts
            .entry(item["op"].as_str().ok_or("positions_op")?)
            .or_insert(0usize) += 1;
    }
    check(
        counts.len() == 20 && counts.values().all(|n| *n >= pages.len()),
        "positions_coverage",
    )?;
    Ok(
        json!({"source":source,"proof":hash(PROOF.1),"rows":extra.len(),"inputs":hash(&serde_json::to_vec(extra)?),
        "binding":[64,111],"events":"synthetic_host_only","WTN_timed":false,"dispatch":false,"authority":[]}),
    )
}

#[test]
fn only_the_pinned_graph_can_require_or_supply_positions() {
    let mut graph = json!({"files":{}});
    for path in [super::ACCESS_FILE, super::resident::FILE, super::heap::FILE] {
        graph["files"][path] = json!(1);
    }
    let mut receipt = json!({"raw":{"columns":[null,null,null,{},[],["heap"]]}});
    assert!(super::version(&graph, &receipt).is_ok());
    graph["files"][FILE] = json!(1);
    assert!(super::version(&graph, &receipt).is_err());
    receipt["raw"]["columns"]
        .as_array_mut()
        .unwrap()
        .push(json!({}));
    assert!(super::version(&graph, &receipt).is_ok());
    graph["files"].as_object_mut().unwrap().remove(FILE);
    assert!(super::version(&graph, &receipt).is_err());
}
