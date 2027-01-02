use super::*;

const SOURCE: &str = "d4c2684c27a299b9b949efef13f4a07cfe0a5c04";
const CONTRACT: &str = "69787387524c793b5f34b86dc9be224a49f2872bd58de6797f95a531dcbd16de";
const ID: &str = "wtn.native.pq-succession.1";

fn restart(pin: &Value, prefix: &Value) -> R<Value> {
    let mandate = pin.as_str().filter(|p| hexword(p)).ok_or(BAD)?;
    let read = json!(["wtn-asset", "pq-succession", mandate, "first", "read"]);
    if !prefix.is_null() && *prefix != read {
        return Err(BAD);
    }
    Ok(
        json!({"prefix":read,"append":["BIN_DIR","HANDOVER_DIR","TEN_PINS"],
        "basis":"caller_pin_only","challenge":"fresh","init":false}),
    )
}

pub(super) fn inspect(v: &Value) -> R<Value> {
    let mut row = match v.as_u64() {
        Some(0) => {
            json!({"wtn":SOURCE,"argv":["wtn-asset","pq"],"pointer":"/transition/floor/succession",
            "id":ID,"sha256":CONTRACT,"hold_exit":2})
        }
        Some(1) => json!({"suite":SUITE,"handover":"wtn.native.pq-handover.2",
            "requires":["externally_authenticated_mandate","six_independent_pins","fresh_external_latest","caller_io_deadline"],
            "legacy":"pinned_genesis_read_only","operators":1}),
        Some(2) => json!({"prefix":["wtn-asset","pq-succession","MANDATE_SHA256"],
            "read":["first","read","BIN_DIR","HANDOVER_DIR","TEN_PINS"],
            "stdin":["proof.parts","retirement_trust","proposal","remaining_operation_frames"],
            "challenge":"new"}),
        Some(3) => {
            json!({"pins":["policy_root","founder_root","pool_root","latest_root","images","handover","record_trust","record_scope","plan","checkpoint"],
            "candidate_as_pin":false,"ack_lost":"read_only"})
        }
        None if v["id"] == ID
            && v.as_object().is_some_and(|m| m.len() == 27)
            && hash(v) == CONTRACT =>
        {
            json!({"profile_match":true,"next":["pq_succession",1],"scope":"discovery_only"})
        }
        None if v.is_array() => {
            let [pin, prefix] = v.as_array().ok_or(BAD)?.as_slice() else {
                return Err(BAD);
            };
            restart(pin, prefix)?
        }
        _ => return Err(BAD),
    };
    for key in ["verified", "activation", "write"] {
        row[key] = json!(false);
    }
    Ok(row)
}
