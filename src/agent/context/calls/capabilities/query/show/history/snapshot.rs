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
        "event_snapshot_costs" => [
            json!({"query":["work","event_snapshot"],"probe":[13,109],"pairs":["work",["pairs","event_snapshot","holdout",0]],"proof":"event_snapshot.smt2","raw":"/ledger/raw/phase/3/10"}),
            json!({"baseline":"WTN.add+snapshot","candidate":142,"metrics":["sum_ns","max_peak_B"],"separate":["prepare_143_ns","replay_120"],"check":["receipt","payload","file","cut","later_head"],"promote":false,"authority":[],"dispatch":false,"retry":false}),
        ],
        _ => return None,
    })
}
