use super::{
    BAD, BufRead, CAPS, CustodyMessage, Header, INDEX, R, REVISION, SUITE, Value, item, json,
    prompt, proofs,
};
use crate::{
    checkpoint::{APPOINT, appoint},
    cutover::{HANDOVER, SECONDS},
    library::hash,
};

pub(in crate::cutover::custody) fn extended_hint() -> Value {
    json!({"source":[17,88,1],"suite":SUITE,"checks":"appointments_and_custody",
        "slots":[1,14],"ttl_s":SECONDS,
        "excludes":["retiring_validators","ledger_replay","issuer_authority"]})
}

pub fn custody_extended() -> Value {
    let mut out = extended_hint();
    let detail = json!({
        "wtn":REVISION,"argv":["external_candidate_sha256[6]","retained_challenge_sha256","now_s","elapsed_since_challenge_s"],
        "live":INDEX,"requires":"external pins, retained challenge and observation clocks",
        "clock":"caller_supplied_snapshot_only","stdin":"compact_sorted_json_lf",
        "records":["statement","exact_prompt","report",["slots_1_through_15","trust","if_slot_le_14:handover_signatures","if_live:custody_signatures"],"eof"],
        "signature_rows":["key_index_zero_based","signature_base64"],"keys":"base64","caps_B_including_lf":CAPS,
        "trust_digest_order":super::TRUST,
        "ir":["slot threshold members signatures reported",APPOINT],
        "proof":["proof/ledger/custody_appointments.smt2","proof/ledger/custody_quorum.smt2","proof/ledger/checkpoint.smt2"],
        "current":null,"sign":false,"write":false,"retry":false,"authority":[]
    });
    for (key, value) in detail.as_object().unwrap() {
        out[key] = value.clone();
    }
    out
}

pub(super) fn message(
    input: &mut impl BufRead,
    h: &Header,
    slot: usize,
    purpose: &str,
    threshold: u64,
    keys: Vec<Vec<u8>>,
) -> R<CustodyMessage> {
    let signatures = item(input, CAPS[4])?;
    let rows = signatures.as_array().ok_or(BAD)?;
    let counts = [
        slot as u64,
        threshold,
        keys.len() as u64,
        rows.len() as u64,
        h.report["archived"][slot].as_u64().ok_or(BAD)?,
    ];
    if appoint(&counts)? != 1 {
        return Err(BAD);
    }
    let subject = hash(&json!([
        HANDOVER,
        h.statement[10][slot],
        h.report["candidate"][5],
        null
    ]));
    Ok(CustodyMessage {
        signatures: proofs(rows, keys.len())?,
        message: prompt::message(&h.statement, HANDOVER, slot, purpose, subject)?,
        keys,
    })
}
