use super::*;
pub(super) fn describe(key: &str) -> Option<[Value; 2]> {
    Some(match key {
        "phase_ingest" => [
            json!({"wire":[64,138,"revision","phase_counts_lf","reply_B","max_hex_B"],
                "out":[64,138,["source_B","rows","positions"],"sha256","quote",false],
                "quote":[126,127,130],"inverse":"ordered_ranges","argv":[64,138,"revision","reply_B","max_hex_B"],
                "stdin":"raw","host":1891,"costs":1892,"dispatch":false}),
            json!({"example":[64,138,"a".repeat(64),"phase_counts c9 c10\nphase_counts c3\n",512,96],
                "task":"phase_ingest","args":"wire[2..]","min":["phase_ingest_min","ranges_B"],"reuse":[4],"next":[133,134],"authority":[]}),
        ],
        "wtn_phase_ingest" => [
            json!({"argv":[138,"dir","revision","approved_source_sha256","lo","hi","positions","reply_B"],
            "stdin":"phase_counts_lf","out":"WTN.snapshot.jsonl","read_only":true,"compile":1890,"costs":1892,
            "schema":"bridge/protocol.json#/matched/phase_ingest","dispatch":false,"retry":false}),
            json!({"line":["phase_counts",[" c","u16","step=1"],"LF"],"leading_zero":false,"rows":[1,1024],"ids_per_row":[1,32768],
            "input_B":crate::book::phase::batch::snapshot::MAX_INPUT,"positions":[1,33554432],"reply_B":[1,1048576],
            "unknown":"reject","approval":"exact_stdin_from_host","ledger":"pinned"}),
        ],
        "phase_ingest_costs" => [
            json!({"query":["work","phase_ingest"],"probe":[13,100],"pages":"ingest_pages","pairs":["work",["pairs","phase_ingest","holdout",0]],
            "proof":"phase_ingest.smt2","raw":"/ledger/raw/phase/16"}),
            json!({"baseline":"WTN.snapshot","candidate":138,"shared_WTN":"phase_program","same_stdin":true,
            "include":["input","verify","compile","read","output"],"metrics":["elapsed_ns","peak_bytes"],"dispatch":false,"authority":[]}),
        ],
        "phase_refresh" => [
            json!({"wire":[64,139,"receipt","revision","reply_B"],"receipt":[126,127,130],
                "source":1890,"costs":1911,"route":1832}),
            json!({"task":"phase_refresh","dispatch":false,
                "query":["work",["phase_rebind",["ref","row",4],"revision","reply_B"]]}),
        ],
        "phase_refresh_costs" => [
            json!({"query":["work","phase_refresh"],"pairs":["work",["pairs","phase_refresh","holdout",0]],"probe":[13,105]}),
            json!({"baseline":"phase_patch.route","candidate":139,"gate":["train","holdout"],"units":["ns","heap_B"]}),
        ],
        _ => return None,
    })
}
