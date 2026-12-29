use super::*;
pub(super) fn describe(key: &str) -> Option<[Value; 2]> {
    Some(match key {
        "phase_source" => [
            json!({"wire":[64,140,"revision","snapshot_lf","max_hex_B"],"out":[64,140,["source_B","mask","reads"],"sha256","quote",false],
            "quote":[112,141],"argv":[64,140,"revision","max_hex_B"],"stdin":"raw","host":1921,"costs":1923,"dispatch":false}),
            json!({"example":[64,140,"a".repeat(64),"phases c3 c1 c1\nphase_runs c3 c1 c1\n",128],"task":"phase_source","args":"wire[2..]","authority":[]}),
        ],
        "wtn_phase_source" => [
            json!({"argv":[140,"dir","revision","approved_source_sha256","lo","hi","reads","reply_B"],"stdin":"snapshot_lf","out":"WTN.snapshot.jsonl","compile":1920,"costs":1923,"read_only":true,"dispatch":false,"retry":false}),
            json!({"ordered_subset":["phase_counts","phases","phase_runs"],"same_ids":true,"name":"c+canonical_u16","ids":[1,32768],"repeat":true,"reads":"ids*lines","input_B":crate::book::phase::source::MAX_INPUT,"approval":"exact_stdin_from_host","literal":1922}),
        ],
        "wtn_phase_literal" => [
            json!({"argv":[141,"dir","approved_literal_seal","lo","hi","reads","reply_B"],"stdin":"literal_frame","compile":1920,"read_only":true,"dispatch":false,"retry":false}),
            json!({"frame":[141,1,"mask","revision_32","ids_u16le"],"ids":[1,32768],"independent_approval":true,"source":1921,"reply_B":[1,1048576]}),
        ],
        "phase_source_costs" => [
            json!({"query":["work","phase_source"],"pairs":["work",["pairs","phase_source","mixed_holdout",0]],"probe":[13,79],"pages":"source_pages","raw":"/ledger/raw/phase/18"}),
            json!({"baseline":"WTN.snapshot","candidate":140,"same_stdin":true,"include":["compile","approve","read","render"],"proof":"phase_source.smt2","dispatch":false,"authority":[]}),
        ],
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
