use super::*;

pub(super) fn wire() -> Value {
    json!({"wire":[64,147,"request64_cap0","approved_events_sha256","grants|null"],
        "task":"commit_effects","args":"wire[2..]","ops":[114,128,131,136,142],"alternate":[128,131],
        "out":[64,147,"choice_op|null","limits",["[op,seal,frame_B,denied|null]"],false]})
}

pub(super) fn rows() -> Vec<Value> {
    let recovery = more("event_recovery");
    let request = more("commit_windows");
    vec![
        json!({"example":[64,147,request[0]["example"],recovery[0]["example"][3],null]}),
        json!({"grants":"one_per_op_max",
            "grant":["op","pre_revision","seal","approved_events_sha256","...limits"],
            "limits":["verbs","rows","statements_B","reads","lo","hi","positions","view_B"],
            "114":"limits[0..6]","reads":[1,2,4,8,16],"16":"optional_fault_detail"}),
        json!({"deny_bits0":["revision","seal","approved","verbs","rows","statements_B","reads","lo","hi","positions","view_B","absent"],
            "choose":"min_frame_B_then_op_given_exact_grant_and_same_work","null":"hold",
            "before_submit":["replace_request_op_with_choice",129,"save_recovery","host_recheck_live_head"],
            "scope":"static_only","independent_grant":true,"authority":[],"dispatch":false,"retry":false}),
    ]
}
