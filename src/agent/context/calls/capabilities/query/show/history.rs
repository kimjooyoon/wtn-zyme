use super::*;
mod ingest;
mod matrix;
mod snapshot;
use crate::book::fused::{
    history::{OP, OUTPUT, WIRE, pick},
    recovery::{CAP, MAX},
};

fn example() -> Option<Value> {
    let q = streaming::more("event_recovery").first()?["example"].clone();
    let ticket = crate::Agent::open(None).ok()?.request(&q).ok()?;
    Some(json!([64, OP, ticket, [q[4][6], q[4][7]], 512]))
}

fn task(op: u8, arity: usize) -> Value {
    let mut wire = Vec::with_capacity(arity + 2);
    wire.extend([json!(64), json!(op)]);
    wire.extend((0..arity).map(|i| json!({"1":[i]})));
    json!([1,arity,[wire],[{"0":[0]}]])
}

pub(super) fn window_spec(program: bool) -> Value {
    let (op, plan, host, costs) = if program {
        (131, json!(131), 1791, 1792)
    } else {
        (128, json!("plan_op"), 1751, 1752)
    };
    json!({
        "wire":[64,op,"pre_revision","key45","src2","params","ranges","frame_hex_budget_B"],
        "ranges":[["start","width"],["start","width","step","rows"]],
        "out":[64,[op,3,"pre_revision","seal"],["writes","verbs","positions","lookups","frame_B",[plan,"rows","lo","hi","view_B"]],"frame_hex|null",false],
        "host":host,"costs":costs,"dispatch":false,"authority":[]})
}

pub(super) fn windows(program: bool) -> Vec<Value> {
    let Some(q) = streaming::more("commit_events")
        .first()
        .map(|s| s["example"].clone())
    else {
        return vec![];
    };
    if program {
        return vec![
            json!({"example":[64,131,q[2],q[3],q[4],q[5],[[0,8,0,16],[7,2,-1,5]],0]}),
            json!({"task":task(131,6),"before_submit":[64,129,"before_B","host_approved_sha256","request131_cap0","max_hex_B"],
                "resume":1760,"retry":false}),
            streaming::emit(131),
        ];
    }
    vec![
        json!({"example":[64,128,q[2],q[3],q[4],q[5],[[0,8],[7,2,0,2]],0]}),
        json!({"task":task(128,6),
            "selector":1740,"ticket":[64,117,"before_B","host_approved_sha256","request128_cap0"],
            "approval":"host_sha256_exact_events_46","retry":false}),
        streaming::emit(crate::book::fused::windows::OP),
    ]
}

pub(super) fn describe(n: &Node) -> Option<[Value; 2]> {
    let rows = match n.key {
        "event_resume" => {
            let q = streaming::more("event_recovery").first()?["example"].clone();
            let req = &q[4];
            [
                json!({"wire":[64,129,"before_B","host_approved_sha256","request114_or_128_or_131_or_136_or_142_cap0","max_hex_B"],
                    "out":[64,129,"ticket117","read120","positions_or_null",false],
                    "task":task(129,4),
                    "host":1761,"costs":1762,"save":"before_submit","authority":[],"dispatch":false,"retry":false}),
                json!({"example":[64,129,0,q[3],[64,128,req[2],req[3],req[4],req[5],[[0,2,2,5]],0],256],
                    "args":"example[2..]","next":[3,4],"if_null":"budget"}),
            ]
        }
        "wtn_window_history" => [
            json!({"argv":[120,"dir","independent_host_key_117","current_head_sha256","ledger_B","max_output_B","read_mask","claim_lo","claim_hi","max_positions"],
                "stdin":"unhex(read120[4])","read_only":true,"ack":false,"dispatch":false,"retry":false,
                "out":"ordered_historical_phase_rows_jsonl","compile":1760,"costs":1762}),
            json!({"selector":[128,"original_ranges"],"program":[131,"original_ranges"],"matrix":[136,"original_windows"],"snapshot":[142,"snapshot_lf"],"modes":[120,121],"selected":1645,"grant":"all_cuts_including_skipped",
                "positions":[1,33554432],"unknown":"hold","ordinary_114":1622,"observe":1591,"schema":"bridge/protocol.json#/matched/event_resume"}),
        ],
        "event_resume_costs" => [
            json!({"query":["work","event_resume"],"probe":[13,99],"pairs":["work",["pairs","event_resume","holdout",0]],
                "raw":"/ledger/raw/phase/3/7","parts":["train","holdout"],"scope":"synthetic"}),
            json!({"baseline":"WTN.snapshot_at_each_prefix","candidate":120,"metrics":["sum_elapsed_ns","max_process_peak_B"],
                "prepare":"separate","proof":"event_resume.smt2","retry":false,"authority":[]}),
        ],
        "wtn_commit_window_program" => [
            json!({"bridge":131,"argv":[131,"dir","pre_revision","seal","approved_sha256","verbs","row_cap","byte_cap","read_mask","claim_min","claim_max","positions","view_B"],
                "compile":1790,"stdin":"unhex(frame_hex)","out":["wtn.add_lf","phase_counts.jsonl"],
                "schema":"bridge/protocol.json#/matched/event_program","dispatch":false,"retry":false}),
            json!({"costs":1792,"scope":"retained_after_commit","host":1531,"positions":"sum(width*rows)","view_B":"384*rows",
                "max":[4096,1048576,1024,33554432,393216],"mask":[1,8,16],"stale":19,"uncertain":[21,1591,1761],"retry":false,
                "frame":[131,1,"tokens_B:u16le","canonical_runs_no_header","events46:ascii_lf"],"seal":"post.seal(131,pre_revision,frame)","grant":"exact_131_only"}),
        ],
        "event_program_costs" => [
            json!({"query":["work","event_program"],"probe":[13,102],"pairs":["work",["pairs","event_program","holdout",0]],
                "scope":"prepared_cold_process","compile":"separate_ns","raw":"/ledger/raw/phase/3/8"}),
            json!({"baseline":"WTN.add+snapshot","guard":128,"candidate":131,"gate":"both","parts":["train","holdout"],
                "proof":"event_program.smt2","dispatch":false,"retry":false,"authority":[]}),
        ],
        "wtn_commit_windows" => [
            json!({"bridge":128,"argv":[128,"dir","pre_revision","seal","approved_sha256","verbs","row_cap","byte_cap","read_mask","claim_min","claim_max","positions","view_B"],
                "compile":1750,"stdin":"unhex(frame_hex)","out":["wtn.add_lf","phase_counts.jsonl"],
                "schema":"bridge/protocol.json#/matched/event_windows","dispatch":false,"retry":false}),
            json!({"costs":1752,"scope":"retained_after_commit","host":1531,"positions":"sum(width*rows)","view_B":"384*rows",
                "max":[4096,1048576,1024,33554432,393216],"mask":[1,8,16],"stale":19,"uncertain":[21,1591],"retry":false}),
        ],
        "event_windows_costs" => [
            json!({"query":["work","event_windows"],"probe":[13,98],"pairs":["work",["pairs","event_windows","holdout",0]],
                "scope":"prepared_cold_process","compile":"separate_ns"}),
            json!({"baseline":"WTN.add+snapshot","candidate":128,"gate":"both","parts":["train","holdout"],
                "proof":"event_windows.smt2","dispatch":false,"retry":false,"authority":[]}),
        ],
        "commit_snapshot" | "snapshot_prepare" | "wtn_commit_snapshot" | "event_snapshot_costs" => {
            snapshot::describe(n.key)?
        }
        "phase_source"
        | "wtn_phase_source"
        | "wtn_phase_literal"
        | "phase_source_costs"
        | "phase_ingest"
        | "wtn_phase_ingest"
        | "phase_ingest_costs"
        | "phase_refresh"
        | "phase_refresh_costs" => ingest::describe(n.key)?,
        "phase_matrix" | "wtn_phase_matrix" | "phase_matrix_costs" | "commit_matrix"
        | "matrix_prepare" | "wtn_commit_matrix" | "event_matrix_costs" => matrix::describe(n.key)?,
        "phase_patch" => [
            json!({"wire":[64,134,"source","edits","max_hex_B"],"source":["ranges",126,127,130,134],
                "edits":[["at0","drop","insert_ranges"]],"at0":"original_strict_nonoverlap","rows":[1,1024],
                "out":[64,134,["rows","token_B"],"selector_sha256","hex|null",false],"costs":1831,"rebind":1832}),
            json!({"example":[64,134,[[0,4,2,4]],[[1,2,[[7,1]]]],8192],"task":"phase_patch","args":"example[2..]",
                "consume":[132,131,133,134],"read":"phase_read_patch","quote":"phase_quote_patch","pair":"phase_pair_patch",
                "quote_only":0,"dispatch":false,"retry":false,"authority":[]}),
        ],
        "phase_patch_costs" => [
            json!({"query":["work","phase_patch"],"pairs":["work",["pairs","phase_patch","holdout",0]],
                "probe":[13,105],"arms":[[133,132],[134,132]],"units":["request_ns","peak_heap_B"],"edits":[]}),
            json!({"exclude":["agent","input","stack","RSS","task"],"parts":["train","holdout"],"pairs":31,"block":64,
                "host_costs":1772,"proof":"phase_patch.smt2","authority":[],"dispatch":false,"retry":false}),
        ],
        "phase_rebind" => [
            json!({"query":["work",["phase_rebind","ref","row","revision","reply_B"]],"out":["source",["phase_patch","rebind","decision","task","read_row"]],
                "receipt":["work",["phase_rebind",["ref","row",4],"revision","reply_B"]],"refresh":1910,
                "gate":"both","selector":1830,"costs":1831,"fallback":"phase_read_min","requires":"reviewed_epoch"}),
            json!({"pair":["run","phase_pair_patch",["source","edits","pre_revision","reply_B","key45","src2","params"]],
                "out":["read","quote"],"quote_hex_B":0,"save":1760,"before_submit":"host_approved_sha256",
                "authority":[],"dispatch":false,"retry":false}),
        ],
        "phase_minimize" => [
            json!({"wire":[64,133,"ranges_or_receipt","ranges_B"],"schema":1770,"receipts":[126,127,130,134],
                "out":[64,133,["origin_op_or_0","rows","groups","input_B","minimum_B"],"selector_sha256","ranges|null",false],
                "costs":1821,"pipeline":1822,"authority":[],"dispatch":false}),
            json!({"example":[64,133,[[0,4],[2,4],[4,4],[7,1],[7,1]],32],"task":"phase_minimize","args":"example[2..]",
                "objective":"canonical_json_bytes","cuts_u16":[64,1024],"max":[1024,14337],"quote_only":0,"preserve":["order","overlap","multiplicity"],"retry":false}),
        ],
        "phase_minimize_costs" => [
            json!({"query":["work","phase_minimize"],"pairs":["work",["pairs","phase_minimize","holdout",0]],
                "probe":[13,104],"arms":["expanded_130","minimum_130"],"units":["request_ns","peak_heap_B"],"setup":133}),
            json!({"exclude":["agent","input","stack","RSS","setup"],"parts":["train","holdout"],"pairs":31,"block":64,
                "host_costs":1772,"proof":"phase_minimize.smt2","authority":[],"dispatch":false,"retry":false}),
        ],
        "phase_pipeline" => [
            json!({"call":"task","read":["run","phase_read_min",["ranges_or_receipt","revision","reply_B"]],
                "quote":["run","phase_quote_min",["ranges_or_receipt","pre_revision","key45","src2","params"]],
                "out":["shape","fresh_plan"],"selector":1820}),
            json!({"read":1811,"query":["work","phase_pipeline"],"quote":1790,"quote_hex_B":0,
                "reuse":["scoped","phase_read_min",[{"2":["ref",1]},"revision","reply_B"],[[0,["ref",1]]]],"save":1760,"before_submit":"host_approved_sha256",
                "authority":[],"dispatch":false,"retry":false}),
        ],
        "phase_lowering" => [
            json!({"wire":[64,132,"revision","ranges","reply_B"],"schema":1770,
                "same_reply_as":130,"costs":1812,"tile_B":512,"groups_max":8,
                "fallback":"legacy_or_edge_stream","out_op":[126,127,130],"dispatch":false,"authority":[]}),
            json!({"example":[64,132,"a".repeat(64),[[2048,1024,0,16],[4096,128,-64,33]],65536],
                "task":task(132,3),"args":"example[2..]","max":[65535,32768,1024,1048576],"retry":false}),
        ],
        "phase_lowering_costs" => [
            json!({"query":["work","phase_lowering"],"pairs":["work",["pairs","phase_lowering","holdout",0]],
                "probe":[13,103],"arms":[130,132],"units":["request_ns","peak_heap_B"],"exclude":["agent","input","stack","RSS"]}),
            json!({"block":64,"warm":3,"pairs":31,"parts":["train","holdout"],"gate":"both",
                "host_costs":1772,"proof":"phase_lowering.smt2","dispatch":false,"retry":false,"authority":[]}),
        ],
        "phase_program" => [
            json!({"wire":[64,130,"revision","ranges","reply_B"],
                "ranges":[["start","width"],["start","width","step","rows"]],
                "out":[64,"chosen","shape","frame_B","seal","frame_hex",false],
                "host":1771,"costs":1772,"choose":[[126,1721],[127,1741],[130,1771]],"dispatch":false,"authority":[]}),
            json!({"example":[64,130,"a".repeat(64),[[7,3],[0,8,0,16],[5,1,-1,6]],4096],
                "task":task(130,3),"args":"example[2..]","max":[65535,32768,1024,1048576],
                "select":"keep_126_else_130_if_shorter_than_127","retry":false}),
        ],
        "wtn_phase_program" => [
            json!({"bridge":130,"argv":[130,"dir","seal","claim_min","claim_max","positions","reply_B"],
                "compile":1770,"stdin":"unhex(frame_hex)","out":"wtn.snapshot.jsonl","stale":19,
                "schema":"bridge/protocol.json#/matched/phase_program","dispatch":false,"retry":false}),
            json!({"costs":1772,"positions":"sum(width*rows)","grant":"exact_130_only",
                "shape":1740,"read":"union_only","result":"request_order","write":false,
                "resume":"restore_127_before_128_seal","wire":[1,4,8,"u16le","width_minus_one","bit15_run","i16le_step","u16le_count>=3"]}),
        ],
        "phase_cursor" => [
            json!({"query":["work","phase_cursor"],"probe":[13,101],"host":1771,"timing":1772,
                "arms":["expand_127_sort","borrow_130"],"heap_B":["open_peak","snapshot_peak_including_plan","indexed_peak_including_plan","output_capacity"],
                "exclude":["input","labels","index","stack","RSS"],"parts":["train","holdout"]}),
            json!({"groups_max":8,"lanes":16,"fallback":"sort_edges","repeat":"one_row","rows_max":1024,
                "scope":"phase_counts_synthetic","proof":"phase_cursor.smt2","dispatch":false,"retry":false,"authority":[]}),
        ],
        "phase_program_costs" => [
            json!({"query":["work","phase_program"],"probe":[13,100],"pairs":["work",["pairs","phase_program","holdout",0]],
                "scope":"phase_counts_prepared_cold_process","compile":"separate_ns"}),
            json!({"baseline":"WTN.snapshot","candidate":130,"gate":"both","parts":["train","holdout"],
                "share":"phase_batch.WTN_same_pair","proof":"phase_program.smt2","dispatch":false,"retry":false,"authority":[]}),
        ],
        "phase_batch" => [
            json!({"wire":[64,127,"revision","ranges","reply_B"],
                "ranges":[["start","width"],["start","width","step","rows"]],
                "out":[64,127,["rows","bounds",["words_full","words_read","ids_full","ids_union","segments"],"reply_B"],"frame_B","seal","frame_hex",false],
                "host":1741,"alternative":[126,1720,1721],"costs":1742,"dispatch":false,"authority":[]}),
            json!({"example":[64,127,"a".repeat(64),[[15,2],[0,8,2,3],[5,1,0,2]],4096],
                "task":[1,3,[[64,127,{"1":[0]},{"1":[1]},{"1":[2]}]],[{"0":[0]}]],
                "max":[65535,32768,1024,1048576],"select":"shorter_frame_nonincreasing_words_same_lookup_count","retry":false}),
        ],
        "wtn_phase_batch" => [
            json!({"bridge":127,"argv":[127,"dir","seal","claim_min","claim_max","positions","reply_B"],
                "compile":1740,"stdin":"unhex(frame_hex)","out":"wtn.snapshot.jsonl","stale":19,
                "schema":"bridge/protocol.json#/matched/phase_batch","dispatch":false,"retry":false}),
            json!({"costs":1742,"positions":"sum(width*rows)","labels":12,"grant":"fresh_host_claim_range",
                "read":"union_only","result":"request_order","write":false,"stale_fallback":false}),
        ],
        "phase_batch_costs" => [
            json!({"query":["work","phase_batch"],"probe":[13,97],"pairs":["work",["pairs","phase_batch","holdout",0]],
                "scope":"phase_counts_prepared_cold_process","compile":"separate_ns"}),
            json!({"baseline":"WTN.snapshot","candidate":127,"gate":"both","parts":["train","holdout"],
                "proof":"phase_batch.smt2","dispatch":false,"retry":false,"authority":[]}),
        ],
        "phase_sweep" => [
            json!({"wire":[64,126,"revision",["first","width","step","rows"],"reply_B"],
                "out":[64,126,["spec","bounds",["words_full","words_read","ids_full","ids_read","rolled"],"reply_B"],48,"seal","frame_hex",false],
                "host":1721,"costs":1722,"authority":[],"dispatch":false}),
            json!({"example":[64,126,"a".repeat(64),[256,256,-64,5],4096],
                "task":[1,3,[[64,126,{"1":[0]},{"1":[1]},{"1":[2]}]],[{"0":[0]}]],
                "max":[65535,32768,1024,1048576],"zero_step":"single_row_only","retry":false}),
        ],
        "wtn_phase_sweep" => [
            json!({"bridge":126,"argv":[126,"dir","seal","claim_min","claim_max","positions","reply_B"],
                "compile":1720,"stdin":"unhex(frame_hex)","out":"wtn.snapshot.jsonl","stale":19,
                "schema":"bridge/protocol.json#/matched/phase_sweep","dispatch":false,"retry":false}),
            json!({"costs":1722,"positions":"width*rows","max":[33554432,1048576],"grant":"fresh_host_claim_range",
                "cache_B":[0,2048,16384],"width_cut":4096,"code_bits":4,"labels":12,
                "lookups":"ids_read-abs(step)*rolled","overflow":"tree_replay",
                "fallback":"deals.Ledger","stale_fallback":false,"write":false}),
        ],
        "phase_sweep_costs" => [
            json!({"query":["work","phase_sweep"],"probe":[13,96],"pairs":["work",["pairs","phase_sweep","holdout",0]],
                "scope":"phase_counts_prepared_cold_process","compile":"separate_ns"}),
            json!({"baseline":"WTN.snapshot","candidate":126,"gate":"both","parts":["train","holdout"],
                "proof":"phase_sweep.smt2","dispatch":false,"retry":false,"authority":[]}),
        ],
        "phase_reduce" => {
            let frame = crate::Agent::open(None)
                .ok()?
                .request(&json!([
                    64,
                    112,
                    "a".repeat(64),
                    1,
                    [[1023, -1, 1024, 32]],
                    90
                ]))
                .ok()?;
            [
                json!({"wire":[64,125,"112_seal","112_frame_hex"],"out":[64,125,["mask","shape","bounds","revision"],["word_masks","point_reads"],false],
                       "index":1701,"costs":1702,"dispatch":false,"authority":[]}),
                json!({"example":[64,125,frame[4],frame[5]],"unit":64,"fallback":"wtn.snapshot","grant":"fresh_host_claim_range",
                        "input":1510,"counts":1,"other":"ordered","retry":false}),
            ]
        }
        "phase_index" => [
            json!({"bridge":125,"argv":[125,"dir","seal","claim_min","claim_max"],"compile":1510,"inspect":1700,
                "stdin":"unhex(frame_hex)","out":"wtn.snapshot.jsonl","scope":"read_only_exact_revision","stale":19,
                "schema":"bridge/protocol.json#/matched/phase_index","dispatch":false,"retry":false}),
            json!({"costs":1702,"optimized":"numeric_2..7","fallback":"deals.Ledger","stale_fallback":false,
                "fast_counts":"unit_stride","order":"preserved","write":false}),
        ],
        "phase_reduce_costs" => [
            json!({"query":["work","phase_reduce"],"prior":["work","phase_index"],"probe":[13,95],
                "pairs":["work",["pairs","phase_reduce","holdout",0]],"scope":"phase_counts_prepared_cold_process"}),
            json!({"baseline":["WTN.snapshot",112],"candidate":125,"gate":"both","parts":["train","holdout"],
                "proof":"phase_reduce.smt2","dispatch":false,"retry":false,"authority":[]}),
        ],
        "phase_wire" => [
            json!({"wire":[64,112,"revision","mask",[123,"ids_u16"],"hex_B"],"orders":[112,115,123],
                "dispatch":false,"fallback":"value","max":[32768,512],"costs":1692}),
            json!({"example":[64,112,"a".repeat(64),1,[123,[9,9,6,6,3,3]],90],
                   "same_selector":["show",1691],"request":"json","scope":"ordered_ids"}),
        ],
        "phase_reuse" => {
            let frame = crate::Agent::open(None)
                .ok()?
                .request(&json!([
                    64,
                    112,
                    "a".repeat(64),
                    1,
                    [123, [9, 9, 6, 6, 3, 3]],
                    90
                ]))
                .ok()?;
            [
                json!({"wire":[64,124,"112_seal","112_frame_hex","max_rows_json_B"],
            "out":[64,124,["prior_mask","shape","bounds","prior_revision"],"B","rows|null",false],
            "next":[64,112,"fresh_revision","mask","out[4]","hex_B"],"authority":[],"retry":false,"dispatch":false}),
                json!({"example":[64,124,frame[4],frame[5],64],"exact":"prior_112_only","null":"budget",
                "fresh_grant":true,"native":["book::phase::rebind","prior_reply_B","new_rev","mask","hex_B"],"costs":1692}),
            ]
        }
        "phase_compile_costs" => [
            json!({"query":["work","phase_wire"],"reuse":["work","phase_reuse"],"probe":[13,94],
                   "pairs":["work",["pairs","phase_reuse","holdout",0]],"scope":"resident_release_compiler","dispatch":false}),
            json!({"heap":"peak_allocated_excluding_input","reuse":"setup_paid_once","series":["train","holdout","repeat","fragmented"],
                   "ledger":["work","phase_pack"],"proof":"phase_wire.smt2"}),
        ],
        "phase_pack" => [
            json!({"wire":[64,123,"parts","max_rows_json_B"],"parts":"[claim_u16|[first,step,n,weight]]+",
            "spans":[123,"parts"],"at":[112,113,114,115,120,121],"max":[32768,512],"dispatch":false,
            "out":[64,123,["positions","visits_in","visits_out","spans","folded"],"B","rows|null",false]}),
            json!({"example":[64,123,[9,9,6,6,3,3],64],
            "task":[1,2,[[64,123,{"1":[0]},{"1":[1]}]],[{"0":[0]}]],
            "inline":[64,112,"a".repeat(64),7,[123,[9,9,[6,-3,2,2]]],90],
            "from_112":["show",1691],"reuse":"original_114_frame_only","null":"budget","costs":1683}),
        ],
        "phase_pack_costs" => [
            json!({"query":["work","phase_pack"],"probe":[13,93],"pairs":["work",["pairs","phase_pack","holdout",0]],
            "arms":["WTN.snapshot",112],"compile":"separate","dispatch":false}),
            json!({"ordered":true,"rank":["visits","spans"],"limits":["max_source_spans",512,32768],
            "baseline":"ordered_ids","proof":"phase_pack.smt2","authority":[],"retry":false}),
        ],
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
        "event_pick_prefix" => {
            let base = example()?;
            [
                json!({"wire":[64,pick::PREFIX,"approved_117_key","windows","ordered_indices","max_hex_B"],
                    "out":[64,pick::PREFIX,"selection_key",["windows","selected","layout","selection_B","prefix_B"],"hex_or_null",false],
                    "emit":[64,pick::PREFIX,"expected_selection_key","max_prefix_B"],
                    "max_prefix_B":pick::PREFIX_MAX,"input":"wire_with_hex_budget_0",
                    "host":1646,"dispatch":false,"authority":[],"retry":false}),
                json!({"example":[64,pick::PREFIX,base[2][2],1,[-1],0],"same_as":1645,"source":1621,
                    "unknown":"hold","verify":"host_121_after_join","cache_authority":false,
                    "join":["binary_prefix","stored_120_frame"],"windows":[1,MAX],"retains":"all_117_windows",
                    "layout":["bitmap_lsb","indices_u16le","runs_start_count_u16le"],"choose":"min(bytes,layout)"}),
            ]
        }
        "event_pick" => {
            let mut q = example()?;
            q[1] = json!(pick::OP);
            q.as_array_mut()?.insert(4, json!([-1]));
            [
                json!({"wire":[64,pick::OP,"saved_117","selector_or_ordered_selectors","ordered_indices","max_hex_B"],
                    "indices":"0-based.negative_from_end.strict_after_norm",
                    "out":[64,pick::OP,"selection_key",["windows","selected","positions","mask","bounds","layout","selection_B","frame_B"],"hex_or_null",false],
                    "host":1646,"costs":1647,"prefix":1651,"authority":[],"dispatch":false,"retry":false}),
                json!({"example":q,"next":[4],"if_null":"budget","last":[-1],"never":"commit_again"}),
            ]
        }
        "wtn_event_pick" => [
            json!({"argv":[pick::OP,"dir","independent_host_selection_key","current_head_sha256","ledger_B","max_output_B","read_mask","claim_lo","claim_hi"],
                "stdin":"unhex(result[4])","out":"ordered_selected_phase_rows_jsonl","read_only":true,"dispatch":false,"retry":false,"ack":false}),
            json!({"approval":["unsigned","exact_head","117_key","exact_selection","all_windows","original_114_seals","full_mask","full_bounds"],
                "ledger_B":[1,CAP],"output_B":[1,OUTPUT],"max_frame_B":pick::WIRE,"atomic_validation":true,
                "grant":["Selection.new(total,ordered_indices)","grant(approved_117_key)"],"compile":1645,"authority":[],"unknown":"hold"}),
        ],
        "event_pick_costs" => [
            json!({"query":["work","event_pick"],"probe":[13,91],"pairs":["work",["pairs","event_pick","holdout",0]],
                "raw":"/ledger/raw/phase/3/5","arms":["WTN.snapshot_at_selected_prefixes",pick::OP],"prepare":"separate","scope":"synthetic","dispatch":false}),
            json!({"query":["work",["event_pick","selection_key"]],"case_extra":["ticket_117","ordinals",["request_B","prefix_request_B","prefix_B","retained_frame_B"]],"metrics":["sum_elapsed_ns","max_process_peak_B"],"fallback":"verified_prefixes_or_hold","retry":false}),
        ],
        _ => return None,
    };
    Some(rows)
}
