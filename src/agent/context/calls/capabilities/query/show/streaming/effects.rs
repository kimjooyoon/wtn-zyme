use super::*;

use crate::book::{
    effects::forecast as trial,
    effects::stage::{MAX_GRANTS, OP},
    fused::snapshot::stage::MAX_GRANT,
};

pub(super) fn handles(key: &str) -> bool {
    matches!(
        key,
        "commit_effects" | "commit_stage" | "commit_forecast" | "forecast_match"
    )
}

pub(super) fn wire(key: &str) -> Value {
    if key == "commit_forecast" {
        return json!({"bridge":trial::OP,"bin":"wtn-zyme-bridge","argv":[trial::OP,"before_B","reply_cap_B","...grant2070"],
            "stdin":["before_raw","frame_raw","eof"],"compare":2091,"dispatch":false,"authority":[],"retry":false});
    }
    if key == "forecast_match" {
        return json!({"argv":[64,trial::OP,"observed_op","observed_seal","observed_post_sha256"],
            "stdin":["header2090_lf","observed_reply_raw","eof"],"out":[64,trial::OP,"same","diff",false],"authority":[],"retry":false});
    }
    if key == "commit_stage" {
        return json!({"argv":[64,OP],"stdin":"jsonl_then_eof","first":[64,OP,"before_B","approved_events_sha256","request64_cap0"],
            "reply":147,"limits_B":[crate::LIMIT,MAX_GRANTS,MAX_GRANT,MAX_GRANT],"dispatch":false,"retry":false,"authority":[]});
    }
    json!({"wire":[64,147,"request64_cap0","approved_events_sha256","grants|null"],
        "task":"commit_effects","args":"wire[2..]","ops":[114,128,131,136,142],"alternate":[128,131],
        "out":[64,147,"choice_op|null","limits",["[op,seal,frame_B,denied|null]"],false]})
}

pub(super) fn rows(key: &str) -> Option<Vec<Value>> {
    if !handles(key) {
        return None;
    }
    if key == "commit_forecast" {
        return Some(vec![
            json!({"op":[114,128,131,136,142],"grant":2070,"frame":2080,"before":"target_unsigned_lf_or_empty",
                "max_before_B":trial::MAX_BEFORE,"max_before_rows":trial::MAX_ROWS,"max_reply_B":trial::MAX_REPLY}),
            json!({"header":[64,trial::OP,"op","seal","post_sha256","reply_B","reply_sha256",false],
                "out":"header_lf_then_reply_if_cap_positive","max_header_B":trial::MAX_HEADER,"short":"refuse","store":false}),
            json!({"reply":["predicted_ack_lf","predicted_view"],"basis":"supplied_state_only","committed":null,
                "before_submission":"independent_live_head_and_grant_recheck","resume":1760,"retry":false}),
        ]);
    }
    if key == "forecast_match" {
        return Some(vec![
            json!({"diff_bits0":["op","seal","post_sha256","reply_B","reply_sha256"],"max_reply_B":trial::MAX_REPLY,
                "source":"independent_observation_required","same":"all_5_equal"}),
            json!({"committed":null,"settled":null,"trusted":false,"retry":false,"dispatch":false,"uncertain":"hold_read_only","resume":1760}),
        ]);
    }
    let recovery = more("event_recovery");
    let request = more("commit_windows");
    if key == "commit_stage" {
        return Some(vec![
            json!({"example":[64,OP,0,recovery[0]["example"][3],request[0]["example"]]}),
            json!({"then":"independent_grant_rows","schema":2070,"reply":[64,OP,"choice_op|null","denied_in_quote_order","key117|null","read_B",false],
                "null":"hold_eof","choose":"min_frame_B","inputs_lf":true}),
            json!({"read":[120,"key117","max_read_B"],"stdout":"read_B_raw","persist":["key117","read120","sha256(read120)"],"before_write":true,"resume":1760}),
            json!({"write":["choice_op","chosen_seal","max_frame_B","key117","saved_sha256"],"end":"LF_EOF","stdout":"frame_B_raw",
                "requires":"host_recheck_live_head_size_and_grant","interrupted":"hold_read_only","retry":false}),
        ]);
    }
    Some(vec![
        json!({"example":[64,147,request[0]["example"],recovery[0]["example"][3],null]}),
        json!({"grants":"one_per_op_max",
            "grant":["op","pre_revision","seal","approved_events_sha256","...limits"],
            "limits":["verbs","rows","statements_B","reads","lo","hi","positions","view_B"],
            "114":"limits[0..6]","reads":[1,2,4,8,16],"16":"optional_fault_detail"}),
        json!({"deny_bits0":["revision","seal","approved","verbs","rows","statements_B","reads","lo","hi","positions","view_B","absent"],
            "choose":"min_frame_B_then_op_given_exact_grant_and_same_work","null":"hold",
            "before_submit":["replace_request_op_with_choice",129,"save_recovery","host_recheck_live_head"],
            "scope":"static_only","independent_grant":true,"authority":[],"dispatch":false,"retry":false}),
    ])
}
