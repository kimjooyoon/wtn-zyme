use super::*;

use crate::book::{
    effects::forecast as trial,
    effects::stage::{MAX_GRANTS, OP},
    fused::snapshot::stage::MAX_GRANT,
};

pub(super) fn handles(key: &str) -> bool {
    matches!(
        key,
        "commit_effects"
            | "commit_stage"
            | "commit_forecast"
            | "forecast_match"
            | "forecast_record"
            | "forecast_pin"
            | "forecast_reconcile"
            | "forecast_limits"
            | "forecast_chain"
            | "forecast_range"
            | "forecast_replies"
            | "commit_order"
            | "wtn_commit_order"
            | "observed_order"
    )
}

pub(super) fn wire(key: &str) -> Value {
    if key == "observed_order" {
        return json!({"argv":[64,155,"count","records_sha256","bridge_sha256","last_post_sha256"],"stdin":["record2100[]","supplied_ack_lf_view_bytes","eof"],"dispatch":false,"retry":false,"authority":[]});
    }
    if key == "commit_order" {
        return json!({"argv":[64,154,"count","key117","bytes","records_sha256"],"stdin":["seed","ordered_statements","read120_raw","eof"],"next":2131,"grant":false,"dispatch":false,"authority":[]});
    }
    if key == "wtn_commit_order" {
        return json!({"bridge":154,"bin":"wtn-zyme-bridge","argv":[154,"dir","host_approved_154","host_approved_writes_sha256","count","key117","end","bytes","cap","verbs","rows","reads","lo","hi","positions"],"input":2130,"dispatch":false,"retry":false,"authority":[]});
    }
    if key == "forecast_range" {
        return json!({"argv":[64,153,"count","records_sha256","key117","head","from_B","limit_B"],"stdin":["record2100[]","eof"],"next":2121,"grant":false,"dispatch":false,"authority":[]});
    }
    if key == "forecast_replies" {
        return json!({"bridge":153,"bin":"wtn-zyme-bridge","argv":[153,"dir","count","records_sha256","token","from_B","limit_B","key117","head","ledger_B","replies_B","reads|24","lo","hi","positions?"],"input":2120,"dispatch":false,"retry":false,"authority":[]});
    }
    if key == "forecast_limits" {
        return json!({"argv":[64,152,"count","key117","bytes"],"stdin":["seed","ordered_statements","read120_raw","eof"],"next":2111,"grant":false,"dispatch":false,"authority":[]});
    }
    if key == "forecast_chain" {
        return json!({"bridge":152,"bin":"wtn-zyme-bridge","argv":[152,"count","key117","end","bytes","cap","verbs","rows","reads","lo","hi","positions"],"input":2110,"next":2101,"dispatch":false,"retry":false,"authority":[]});
    }
    if key == "forecast_record" {
        return json!({"bridge":151,"bin":"wtn-zyme-bridge","argv":[151,"before_B","...grant2070"],"stdin":["before_raw","frame_raw","eof"],"record_B":trial::RECORD_BYTES,"next":2101,"dispatch":false,"retry":false,"authority":[]});
    }
    if key == "forecast_pin" {
        return json!({"argv":[64,151,"count"],"stdin":["record2100[]","eof"],"out":[64,151,"count","records_sha256","image_sha256",false],"next":2102,"dispatch":false,"authority":[]});
    }
    if key == "forecast_reconcile" {
        return json!({"bridge":150,"bin":"wtn-zyme-bridge","argv":[150,"dir","count","records_sha256","key117","head","ledger_B","replies_B","reads|8","lo","hi","positions?"],"stdin":["record2100[]","read120_raw","eof"],"dispatch":false,"retry":false,"authority":[]});
    }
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
    if key == "observed_order" {
        return Some(vec![
            json!({"out":[64,155,"records_sha256","status","matched_rows","verified_B","seen_B","total_B","read_id|null",false],"max_B":crate::book::fused::history::reconcile::observe::MAX_REPORT}),
            json!({"pins":"trusted_saved_2101_and_final_2100_post","count":[1,1024],"record_B":135,"replies_max_B":4194304,"row_state_B":36}),
            json!({"status":["exact","short","changed","trailing"],"prefix":"whole_records_only","changed":"first_complete_mismatch","partial":"discard"}),
            json!({"short":[2120,"from_B=verified_B"],"changed_or_trailing":[2102],"independent_read_required":true,"new_head":"discard_all_fragments"}),
            json!({"scope":"supplied_bytes_only","verified_head":false,"attribution":null,"settled":null,"authority":[],"retry":false}),
            json!({"evidence":[13,154,"n"],"arms":["wtn",131,154],"outside_child_timing":true}),
        ]);
    }
    if key == "commit_order" {
        return Some(vec![
            json!({"out":[64,154,"tag154","writes_sha256","seed_sha256","seed_B","writes_B","count",false],"max_B":256,"valid_WTN":null}),
            json!({"before":[2110,2111,2101],"persist_before_approval":["records","key117","read120"],"binds":["seed","all_writes","frame","records","count","key117"]}),
            json!({"host_review":["tag154","exact_ordered_writes","limits"],"quote_is_approval":false,"forecast_is_approval":false,"retry":false}),
        ]);
    }
    if key == "wtn_commit_order" {
        return Some(vec![
            json!({"stdin":"same_bytes_as_2130","preflight":2111,"limits":2110,"count":[1,1024],"ops":[114,128,131,136,142],"mode":3,"host_only":true}),
            json!({"atomic":"per_commit","stdout":"ack_lf_view_each_step","check":["file_identity","start","revision","statement_grant","post","reply_hash","flush"],"stop":"first_fault"}),
            json!({"uncertain":[-1,21,"step0"],"on_interrupt":"hold","retry":false,"observe":117,"receipt_replay":2102,"attribution":null,"settled":null}),
            json!({"measure":[13,154,"n"],"compared":["WTN.add+snapshot",131,154],"prepare_separate":true,"meter":"ZYME_METER","unbound":"diagnostic","promote":false,"observe":2150}),
            json!({"replay":[13,154,"62.json","run","attempt","n","plan-observations.json","forecast-order.json","trusted_sha256"]}),
            json!({"review":["wtn-zyme-source",12,10],"one":[12,10,"lane0_or_1","sha","run"],"remote":"github_read","meter":["wait4_child_ns_B","sha256","probe_B"],"auto_dispatch":false}),
        ]);
    }
    if key == "forecast_range" {
        return Some(vec![
            json!({"out":[64,153,"token","from_B","end_B",["first0","offset_B"],"last0","total_B","next_B|null",false],"pre":2101,"max_B":256}),
            json!({"window":"[from_B,min(from_B+limit_B,total_B))","limit_B":[1,4194304],"records":"ordered_ack_lf_view","last0":"inclusive","eof":"refuse"}),
            json!({"token":"binds_records_key117_head_from_limit","authority":[],"verified_head":false,"new_head":"discard_all_fragments","retry":false}),
        ]);
    }
    if key == "forecast_replies" {
        return Some(vec![
            json!({"stdin":["record2100[]","read120_raw","eof"],"grant":"independent_read","receipt_bit":8,"content_bit":16,"positions":"as_120"}),
            json!({"stdout":"raw_byte_fragment","length":"end_B-from_B","short":"discard","before_parse":"assemble_and_verify_record_length_and_sha256","may_split_utf8":true}),
            json!({"replies_B":"all_ack_lf_view","total_max_B":4194304,"all_records_checked":true,"same_image_required":true,"mismatch":"hold","diagnose":2102}),
            json!({"evidence":"reconstruction","wire_observed":false,"settled":null,"attribution":null,"authority":[],"retry":false}),
            json!({"measure":[13,153,"n"],"compared":["WTN.add+snapshot","131"],"scope":"ordered_commits","recovery_separate":true,"promote":false}),
            json!({"replay":[13,153,"62.json","run","attempt","n","plan-observations.json","forecast-replies.json","trusted_sha256"],"n":[1,1024]}),
        ]);
    }
    if key == "forecast_limits" {
        return Some(vec![
            json!({"out":[64,152,"count","key117","end","bytes","verbs","rows","reads","lo","hi","positions","records_B",false],"basis":"syntax_and_117_only","valid_WTN":null}),
            json!({"count":[1,1024],"bytes":"seed_plus_contiguous_writes","max_B":trial::MAX_BEFORE,"max_rows":trial::MAX_ROWS,"end":"sha256(seed+writes)","gaps":false}),
            json!({"rows":"all_write_rows","reads":"union|8","positions":"all_logical_reads","independent_approval_required":true,"retry":false}),
        ]);
    }
    if key == "forecast_chain" {
        return Some(vec![
            json!({"stdin":["seed","ordered_statements","read120_raw","eof"],"op":[114,128,131,136,142],"out":"record2100[]","record_B":trial::RECORD_BYTES,"order":"120_cuts","requires":"host_approved_117_and_limits"}),
            json!({"cap":"sum_ack_lf_view_B","max_cap":trial::MAX_REPLY,"all_or_error":true,"partial":"discard","pin":2101,"before_submission":"recheck_live_head_and_each_grant"}),
            json!({"store":false,"committed":null,"settled":null,"trusted":false,"retry":false,"authority":[],"resume":2102}),
            json!({"measure":[13,152,"n"],"env":["WTN","ZYME_BRIDGE"],"oracle":"wtn.add+snapshot","same_prepared_forecast":[151,152],"promote":false}),
            json!({"replay":[13,152,"62.json","run","attempt","n","plan-observations.json","forecast-chain.json","trusted_sha256"],"ci_n":16,"profile":"release"}),
        ]);
    }
    if key == "forecast_record" {
        return Some(vec![
            json!({"preview":2090,"store":false,"record":[151,1,"op","image32","seal32","post32","reply_B_u32le","hash32"],"persist_before_write":true}),
            json!({"save":["record","key117","read120","read120_sha256"],"image":"sha256_exact_host_binary","trust":"independent_host_pin","resume":2102}),
        ]);
    }
    if key == "forecast_pin" {
        return Some(vec![
            json!({"count":[1,1024],"record_B":trial::RECORD_BYTES,"order":"same_as_120_cuts","same_image_required":true}),
            json!({"pin":"persist_at_approval","new_pin_after_restart":false,"authentication":false,"mixed_or_missing":"hold","retry":false}),
        ]);
    }
    if key == "forecast_reconcile" {
        return Some(vec![
            json!({"out":[64,150,"same","count","[first0,mask]|null","mask_or","last_end_B","key117","records_sha256","head",false],"max_B":256,"diff":2091}),
            json!({"grant":"independent_fresh_read","receipt_bit":8,"replies_B":"sum_ack_lf_view","positions":"as_120","pre":[2100,2101],"same_image_required":true}),
            json!({"evidence":"reconstructed_at_recorded_cuts","wire_observed":false,"settled":null,"attribution":null,"uncertain":"hold","dispatch":false,"retry":false}),
        ]);
    }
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
