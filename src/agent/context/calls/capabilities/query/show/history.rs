use super::*;
use crate::book::fused::{
    history::{OP, OUTPUT, WIRE},
    recovery::{CAP, MAX},
};

fn example() -> Option<Value> {
    let q = streaming::more("event_recovery").first()?["example"].clone();
    let ticket = crate::Agent::open(None).ok()?.request(&q).ok()?;
    Some(json!([64, OP, ticket, [q[4][6], q[4][7]], 512]))
}

pub(super) fn describe(n: &Node) -> Option<[Value; 2]> {
    let rows = match n.key {
        "event_history" => [
            json!({"wire":[64,OP,"saved_117","selector_or_ordered_selectors","max_hex_B"],
              "selector":["original_mask","original_spans"],"same_for_all":"selector",
              "out":[64,OP,"ticket_key",["windows","positions","mask","bounds","frame_B"],"hex_or_null",false],
              "requires":[1590,1510],"host":1622,"costs":1623,"authority":[],"dispatch":false,"retry":false}),
            json!({"example":example()?,"next":[4],"windows":[1,MAX],"frame_B":WIRE,"if_null":"budget","never":"commit_again"}),
        ],
        "wtn_event_history" => [
            json!({"argv":[OP,"dir","independent_host_key_117","current_head_sha256","ledger_B","max_output_B","read_mask","claim_lo","claim_hi"],
            "stdin":"unhex(result[4])","out":"ordered_historical_phase_rows_jsonl","read_only":true,"retry":false,"dispatch":false,"ack":false}),
            json!({"approval":["unsigned","exact_head","117_key","raw_windows","original_114_seals","current_mask","current_bounds"],
            "ledger_B":[1,CAP],"output_B":[1,OUTPUT],"max_frame_B":WIRE,"observe":1591,"compile":1621,"atomic_validation":true,
            "unknown":"hold","attribution":null,"durability":null,"authority":[]}),
        ],
        "event_history_costs" => [
            json!({"query":["work","event_history"],"probe":[13,90],"pairs":["work",["pairs","event_history","holdout",0]],
            "raw":"/ledger/raw/phase/3/4","arms":["WTN.snapshot_at_each_prefix",OP],"prepare":"separate","scope":"synthetic","dispatch":false}),
            json!({"metrics":["sum_elapsed_ns","max_process_peak_B"],"fields":["min","p50","p95","p99","max","spread_bp"],"fallback":"verified_prefixes_or_hold","retry":false}),
        ],
        _ => return None,
    };
    Some(rows)
}
