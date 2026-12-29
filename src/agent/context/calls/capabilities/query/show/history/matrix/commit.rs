use super::*;

fn example(prepare: bool) -> Option<Value> {
    let e = streaming::more("event_recovery").into_iter().next()?["example"].clone();
    let q = &e[4];
    let request = json!([
        64,
        136,
        q[2],
        q[3],
        q[4],
        q[5],
        [[1, 2, 5, 3], [[1, 3], [3, 1, 2], [1, 3]]],
        0
    ]);
    Some(if prepare {
        json!([
            64, 137, q[2], q[3], q[4], q[5], request[6], e[2], e[3], 1024
        ])
    } else {
        request
    })
}

pub(super) fn describe(key: &str) -> Option<[Value; 2]> {
    Some(match key {
        "commit_matrix" => [
            json!({"wire":[64,136,"pre_revision","key45","src2","params","matrix",0],"matrix":[["base","windows"],"phases_args_without_revision","sealed_135_at_pre_revision"],
                "task":"commit_matrix","args":"wire[2..7]","preflight":1871,"host":1872,"costs":1873,
                "prior":"reply_B>=384*rows","dispatch":false}),
            json!({"example":example(false)?,"emit":[64,136,"host_approved_seal","max_B"],"stdin":"wire","authority":[],"retry":false,"ticket":[64,117,"before_B","host_approved_sha256","request136_cap0"]}),
        ],
        "matrix_prepare" => [
            json!({"wire":[64,137,"pre_revision","key45","src2","params","matrix","before_B","approved_sha256","recovery_hex_B"],
                "task":"matrix_prepare","args":"wire[2..]","scoped":[4,["ref",0]],
                "out":[64,137,"quote136","resume129",false],"min_hex_B":"2*(23+6*rows)","save_before_submit":"out[3]","unknown":"hold","retry":false,"authority":[],"dispatch":false}),
            json!({"example":example(true)?}),
        ],
        "wtn_commit_matrix" => [
            json!({"argv":[136,"dir","pre_revision","seal","approved_events_sha256","verbs","row_cap","byte_cap","read_mask","lo","hi","positions","view_B"],
                "compile":1870,"prepare":1871,"stdin":"frame","out":["wtn.add_lf","phases_at_commit_lf"],"mask":[1,8,16],"view_B":"384*rows",
                "positions":"repeat*(count+sum(n))","scope":"whole_base"}),
            json!({"frame":[136,1,"directory_B:u16le","base:4xu16le","windows:3xu16le[]","events46:ascii_lf"],"seal":"post.seal(136,pre_revision,frame)",
                "schema":"bridge/protocol.json#/matched/event_matrix","stale":19,"uncertain":21,"recover":[117,120,121],"retry":false,"dispatch":false}),
        ],
        "event_matrix_costs" => [
            json!({"query":["work","event_matrix"],"probe":[13,107],"pairs":["work",["pairs","event_matrix","holdout",0]],"proof":"event_matrix.smt2","raw":"/ledger/raw/phase/3/9"}),
            json!({"baseline":"WTN.add+mcp.initialize.phases","candidate":136,"metrics":["sum_ns","max_peak_B"],"separate":["prepare_137_ns","replay_120"],
                "check":["receipt","payload","file","cut","later_head"],"authority":[],"dispatch":false,"retry":false}),
        ],
        _ => return None,
    })
}
