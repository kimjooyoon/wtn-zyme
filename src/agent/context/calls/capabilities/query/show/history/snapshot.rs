use super::*;
fn sample(prepare: bool) -> Option<Value> {
    let t = streaming::more("event_recovery").into_iter().next()?["example"].clone();
    let q = &t[4];
    let source = "phase_counts c7 c3 c3 c0\nphases c7 c3 c3 c0\nphase_runs c7 c3 c3 c0\n";
    Some(if prepare {
        json!([64, 143, q[2], q[3], q[4], q[5], source, t[2], t[3], 0])
    } else {
        json!([64, 142, q[2], q[3], q[4], q[5], source, 0])
    })
}
pub(super) fn describe(key: &str) -> Option<[Value; 2]> {
    Some(match key {
        "commit_snapshot" => [
            json!({"wire":[64,142,"pre_revision","key45","src2","params","snapshot_lf",0],
            "emit":[64,142,"seal","max_B"],"stdin":"wire|null[6]+LF+source","dispatch":false,"task":"commit_snapshot","args":"wire[2..7]","source":1920,"preflight":1941,"host":1942,"costs":1943,
            "stats":["rows","verbs","reads","visits","frame_B",["112|141","mask","lo","hi","view_bound_B"]]}),
            json!({"example":sample(false)?,"ticket":[64,117,"before_B","host_approved_sha256","request142_cap0"],"dispatch":false,"authority":[],"retry":false}),
        ],
        "snapshot_prepare" => [
            json!({"wire":[64,143,"pre_revision","key45","src2","params","snapshot_lf","before_B","approved_sha256","recovery_hex_B"],
            "out":[64,143,"quote142","resume129",false],"task":"snapshot_prepare","args":"wire[2..]","argv":[64,143],
            "save":"out[3]_before_submit","release":[64,143,"key117","max_B"],"stdin":"wire|null[6]+LF+source","replay":1761,"dispatch":false,"retry":false}),
            json!({"example":sample(true)?,"key":[3,2,2],"size":[3,3,3,4],"unknown":"hold","authority":[]}),
        ],
        "wtn_commit_snapshot" => [
            json!({"argv":[142,"dir","pre_revision","seal","approved_events_sha256","verbs","row_cap","byte_cap","read_mask","lo","hi","max_reads","view_B"],
            "stdin":"frame","out":["wtn.add_lf","WTN.snapshot_at_cut_jsonl"],"mask":[1,2,4,8,16],
            "reads":"ids*lines","view_bound_B":"384*lines+ids*code_lines","compile":1940,"prepare":1941}),
            json!({"frame":[142,1,"payload_words:u16le","frame112_or_141:35+2*words","events46:ascii_lf"],
            "history":["words:u16le",142,"112|141","mask","payload"],"stale":19,"uncertain":21,"recover":[117,120,121],
            "schema":"bridge/protocol.json#/matched/event_snapshot","dispatch":false,"retry":false}),
        ],
        "snapshot_stage" => [
            json!({"argv":[64,144],"stdin":["143_cap0_LF","6=inline|N+raw"],
            "quote":1941,"read":[120,"key117","cap_B"],"out":["quote143_LF","recovery120","frame142"],
            "write":[142,"seal142","cap_B","key117","sha256(recovery120)"],"grants":"host_LF_LF_EOF",
            "authority":[],"dispatch":false,"retry":false}),
            json!({"bytes":["quote[3][3][3][4]","quote[2][2][4]"],"save":"recovery120_before_write_grant",
            "unknown":"hold","partial":"discard","read_only_replay":1761,"costs":1961,"limit_B":[crate::LIMIT,crate::book::phase::source::MAX_INPUT,crate::book::fused::snapshot::stage::MAX_GRANT]}),
        ],
        "wtn_snapshot_session" => [
            json!({"bin":"wtn-zyme-stage","argv":[145,"dir","pre_revision","seal","approved_events_sha256","verbs","row_cap","byte_cap","read_mask","lo","hi","max_reads","view_B","key117"],
            "stdin":1960,"stdout":["quote143_LF","recovery120","frame142","wtn.add_lf","WTN.snapshot_at_cut_jsonl"],"host":1942,"costs":1971}),
            json!({"stage":1960,"owner":"trusted_host_stdin","before_write_grant":"save_recovery120","cut":"locked_size=before_B","stale":19,
            "uncertain":21,"missing_ack":"read_only_recovery","recover":[117,120,121],"receipt":"add_lf_only","dispatch":false,"retry":false,"authority":[]}),
        ],
        "history_join" => [
            json!({"wire":[64,146,"saved_129_or_143_with_120_hex[]","hex_B"],"task":"history_join","args":"wire[2..]",
                "argv":[64,146,"count"],"stdin":["repeat_count","quote129_or_143_cap0_LF","raw120","then_EOF"],
                "out":[64,146,"quote120","positions_or_null",false],"key":[2,2],"release":[64,146,"count","key117","max_B"],
                "limit":[MAX,crate::book::fused::history::join::META,WIRE],"host":1991,"costs":1992}),
            json!({"from":[1760,1941,1960,1970],"order":"nonoverlap","release":"raw120","authority":[],"retry":false,
                "write":false,"unknown":"hold","approval":"independent_group_117","verify":"ledger_before_output"}),
        ],
        "wtn_history_join" => [
            json!({"bridge":146,"argv":[146,"dir","count","key117","head","ledger_B","reply_B","mask","lo","hi","positions?"],
                "stdin":1990,"out":"ordered_snapshot_jsonl","costs":1992,"limits":[CAP,OUTPUT],"positions":"required_for_windows"}),
            json!({"schema":"bridge/protocol.json#/matched/history_join","authorization":"host_argv","receipt":false,
                "partial":"discard","unknown":"hold","dispatch":false,"retry":false,"authority":[]}),
        ],
        "history_join_costs" => [
            json!({"query":["work","history_join"],"key":["work",["history_join","key117"]],"pairs":["work",["pairs","history_join","holdout",0]],
                "probe":[13,112],"proof":"history_join.smt2","raw":"/ledger/raw/phase/3/13"}),
            json!({"baseline":"WTN.snapshot_at_each_prefix","candidate":146,"input":"saved_129_LF_raw120","metrics":["sum_elapsed_ns","max_process_peak_B"],
                "case_extra":["cuts","saved_B","joined_B","positions"],"scope":"synthetic_windows","retry":false,"promote":false}),
        ],
        "ledger_decision" => [
            json!({"query":["work",["decide","ledger"]],"route":["work",["decide","history_join"]],
                "exact":["work",["decide","ledger","stamp"]],"explain":["work",["decide","event_program","holdout"]],
                "proof":"ledger_decision.smt2","routes":crate::book::decision::TABLES.len()}),
            json!({"parts":["train","holdout"],"bound":"min_baseline/max_candidate","peer_no_loss":[131,128],
                "stamp":["source","route","part","input","pointer"],"dispatch":false,"retry":false,"authority":[],"promote":false}),
        ],
        "session_decision" => [
            json!({"query":["work",["decide","event_session"]],"explain":["work",["decide","session_split","holdout"]],
            "pair":["work",["pairs","session_split","holdout",0]],"proof":"session_decision.smt2","costs":1971}),
            json!({"require_all":[["event_session","session_split"],["train","holdout"]],
                "order":["sum_ns","max_process_peak_B"],"bound":"min_baseline/max_candidate",
                "fallback":"144+142","dispatch":false,"retry":false,"authority":[],"promote":false}),
        ],
        "event_session_costs" => [
            json!({"query":["work","event_session"],"probe":[13,111],"pairs":["work",["pairs","event_session","holdout",0]],
            "split":["work",["pairs","session_split","holdout",0]],"proof":"event_session.smt2","raw":"/ledger/raw/phase/3/12"}),
            json!({"baseline":["WTN.add+snapshot","144+142"],"candidate":145,"metrics":["sum_ns","max_rss_B"],
            "equal":["143","120","142","ack","snapshot","file"],"synthetic_grants":true,"durable_ack":false,"dispatch":false,"retry":false,"promote":false}),
        ],
        "event_stage_costs" => [
            json!({"query":["work","event_stage"],"probe":[13,110],"pairs":["work",["pairs","event_stage","holdout",0]],
            "proof":"event_stage.smt2","raw":"/ledger/raw/phase/3/11","prepared":1943}),
            json!({"baseline":"WTN.add+snapshot","candidate":"144+142","metrics":["sum_ns","max_rss_B"],
                "compiler":["143+143+142","144","ns","heap_B"],"synthetic_grants":true,"durable_ack":false,
                "dispatch":false,"retry":false,"promote":false}),
        ],
        "event_snapshot_costs" => [
            json!({"query":["work","event_snapshot"],"probe":[13,109],"pairs":["work",["pairs","event_snapshot","holdout",0]],"proof":"event_snapshot.smt2","raw":"/ledger/raw/phase/3/10"}),
            json!({"baseline":"WTN.add+snapshot","candidate":142,"metrics":["sum_ns","max_peak_B"],"separate":["prepare_143_ns","replay_120"],"check":["receipt","payload","file","cut","later_head"],"promote":false,"authority":[],"dispatch":false,"retry":false}),
        ],
        _ => return None,
    })
}
