use crate::{R, Value, json, tranche::Step};
pub mod live;
mod lookup;
pub use lookup::{blood_modules, blood_scopes, blood_sources};

pub(crate) const STEPS: &[Step] = &[Step {
    id: 2320,
    key: "proof.blood",
    name: "blood_lean",
    fields: &["0 graph|1 neighbors|2 verify|3 replay|4 trust|5 roots|6 setup|[] query"],
    tags: "blood_lean blood-lean bloodlean impact edits proof kernel theorem replay lean4export module dependency",
    out: "index_only or local command plan",
    after: None,
}];

pub(crate) fn run(op: &str, args: &[&Value]) -> R<Value> {
    let ("blood_lean", [arg]) = (op, args) else {
        return Err((27, 0));
    };
    if let Some(args) = arg.as_array() {
        return lookup::query(args);
    }
    let view = match arg.as_u64() {
        Some(0) => {
            json!({"argv":["cargo","run","--offline","--locked","--quiet","--example","blood"],
            "kernel":crate::BLOOD_LEAN_REVISION,"engine":"blood-lean","frontend":"Lean 4.34.1"})
        }
        Some(1) => json!({"append":["--","find","PATH_OR_MODULE","OFFSET"],"base":["blood_lean",0],
            "columns":["source","scope","imports","used_by"],"first":0}),
        Some(2) => {
            json!({"argv":["sh","ci/blood/check.sh","GROUP","NEW_DIR"],"all":"all","packet":"GROUP/proof.ndjson","receipt":"GROUP/index.json"})
        }
        Some(3) => {
            json!({"argv":["sh","ci/blood/check.sh","replay","GROUP_DIR","INDEX_SHA256"],"pin":"independently_retained","lean_required":false,"current":null})
        }
        Some(4) => {
            json!({"verifier":"blood-lean","verifier_tests":"upstream_only","replay":"product_proof",
            "frontend":"Lean 4.34.1","proof":"exported_theorems_only","unverified":["source_intent","runtime","issuer"],
            "axioms":["propext","Classical.choice","Quot.sound"],"fallback":false})
        }
        Some(5) => {
            json!({"append":["--","roots","GROUP_DIR","INDEX_SHA256","NAME_PART","OFFSET"],"base":["blood_lean",0],"first":0,"status":"index_only"})
        }
        Some(6) => {
            json!({"offline":["BLOOD_KIT","BLOOD_LEAN_ROOT","WTN_ROOT","DEALS_ROOT"],"fetch":"BLOOD_FETCH=1","targets":["macos-arm64","linux-arm64"],"cargo":"locked offline"})
        }
        _ => return Err((27, 0)),
    };
    Ok(view)
}
