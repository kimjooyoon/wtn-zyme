use super::*;
mod commit;

pub(super) fn describe(key: &str) -> Option<[Value; 2]> {
    let pin = "00".repeat(32);
    Some(match key {
        "phase_matrix" => [
            json!({"wire":[64,135,"revision",["first","step","count","repeat"],"windows","reply_B","max_hex_B"],
                "windows":[["offset","n",1],["offset","n","stride","offset_delta","rows"]],
                "c":[0,65535],"n_repeat_max":32768,"rows_max":256,"costs":1852,"host":1851,
                "quote":0,"out":[64,135,["rows","bounds","work","reply_B"],"frame_B","seal","hex_or_null",false]}),
            json!({"example":[64,135,pin,[0,1,6,2],[[2,3,1,-1,2],[2,3]],4096,256],"task":"phase_matrix",
                "mcp":"phase_matrix_mcp","named":[64,135,"revision","phases_args","reply_B","max_hex_B"],
                "args":{"ids":{"prefix":"c","first":"0","count":6,"grow":true},"repeat":2,"windows":[[2,3],[1,3],[2,3]]},
                "authority":[],"dispatch":false}),
        ],
        "wtn_phase_matrix" => [
            json!({"argv":[135,"root","host_approved_seal","lo","hi","positions","reply_B"],
                "input":"binary","answer":["columns","day","revision","rows"],"id":"c{u16_decimal}",
                "positions":"repeat*(count+sum(n))","scope":"entire_base","columns":"base_first_occurrence",
                "revision":"exact_live","approval":"independent","writes":false}),
            json!({"frame":[135,1,"revision32","reply_B:u32le",["first","step","count","repeat"],["offset","n","stride"]],
                "units":"u16le","bytes":"46+6*rows","max":1582,"task":1850,"schema":"bridge/protocol.json#/matched/phase_matrix",
                "authority":[],"retry":false,"dispatch":false}),
        ],
        "phase_matrix_costs" => [
            json!({"query":["work","phase_matrix"],"pairs":["work",["pairs","phase_matrix","holdout",0]],
                "probe":[13,106],"proof":"phase_matrix.smt2","metrics":["elapsed_ns","peak_bytes"],
                "baseline":"wtn.mcp.initialize.phases","candidate":135,"compile_ns":"separate"}),
            json!({"work":["base","logical","flat_points","fold_points","flat_words","fold_words"],
                "select":"min_per_backend","tie":"flat","storage_probe":["ZYME_MATRIX_PAIRS=1","cargo","test","--release","--lib","matrix_workspace","--","--nocapture"],"scope":"cold_process_warm_files_prepared_requests",
                "authority":[],"dispatch":false,"retry":false,"promote":false}),
        ],
        _ => return commit::describe(key),
    })
}
