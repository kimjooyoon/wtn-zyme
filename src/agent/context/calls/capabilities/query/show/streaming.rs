use super::*;
mod effects;

pub(super) fn emit(op: u8) -> Value {
    json!({"emit":{"argv":[64,op,"expected_seal","max_B"],"stdin":"wire_with_hex_budget_0","stdout":"frame","api":"Agent.prepare_commit.header+release","dispatch":false}})
}

pub(super) fn more(key: &str) -> Vec<Value> {
    if let Some(rows) = effects::rows(key) {
        return rows;
    }
    if matches!(key, "commit_windows" | "commit_window_program") {
        return super::history::windows(key == "commit_window_program");
    }
    if matches!(key, "column_plan" | "column_batch") {
        let row = json!(["body_mode", [["2025-11-25", true], "read", "body"]]);
        return vec![json!({"example":[64,107,[row,row],512],"next":[3],
            "if_null":"increase_cap_or_partition","implicit_execution":false})];
    }
    if matches!(key, "indexed_plan" | "indexed_batch" | "checked_plan") {
        let a = [1, 2, 1, 1];
        let b = [1, 2, 1, 2];
        let rows = (0..3)
            .map(|i| json!(["reader_reset", if i % 2 == 0 { [a, b] } else { [b, a] }]))
            .collect::<Vec<_>>();
        if key == "checked_plan" {
            return vec![
                json!({"example":[64,116,rows,128,2048],"next":[4],"over_cap":"null","compile_only":true}),
            ];
        }
        return vec![
            json!({"example":[64,110,rows,128],"next":[3],"if_null":"partition",
            "wire":"lower_hex","cells":"row_major_first_use","width_B":"1_if_bank_le_256_else_2_LE","expand_limit_B":262144}),
        ];
    }
    if key == "payout_positions" {
        return vec![
            json!({"receipts":{"ids":"names","revision":"snapshot","runs":false},
                   "claims":{"ids":"names","revision":"receipts.revision","original":true,"include_text":true,"same_text":true},
                   "require":"same_host_unpaged","purchase":false,"trust":"authenticated_host_only"}),
            json!({"slots":["order_first_0","payout_row_0|null","original_slot_0|null"],
                   "payment":"historical","use":"unknown","read_grant":false,"authority":[],"retry":false,
                   "next":[820,840,848],"source_probe":[13,77],"observations":["work","columns"]}),
        ];
    }
    if key == "retained_page" {
        return vec![
            json!({"example":[64,108,[[1,2,1,1],[[1,0,1,3,1,0]],[],[1,2,1,2],[],[1,2,1,2]],[[1,"ff"]],16],
            "scope_fields":["pin","orders","pinned","head","live","seal"],"scope_schema":785,
            "output_item":"original|prior_visible_index|null","hold":["stale","oversize_head"],
            "surface":"preview","issuer":"WTN","verify":["wtn-zyme-source",13,74]}),
        ];
    }
    if key == "epoch_batch" {
        return vec![json!({
            "example":[64,105,[[1,7,[[2,1,0,11]]],[1,8,[[2,1,0,12]]]],
                [[965,[1,2,3,4],[1,8],[7]],[965,[1,2,3,4],[1,8],[7,8]]],256],
            "task":[1,3,[[64,105,{"1":[0]},{"1":[1]},{"1":[2]}]],[{"0":[0]}]],
            "root_arg":"rev","roots_arg":"revs","pair_arg":["rev","handle"],
            "step":[960,969],"on_error":"reject_all"
        })];
    }
    if key == "event_recovery" {
        let Some(mut q) = more("commit_events").first().map(|s| s["example"].clone()) else {
            return vec![];
        };
        q[8] = json!(0);
        let Ok(crate::agent::Reply::Events(rows, _)) =
            crate::target::lower(&q[4], Some((&q[3], &q[5])))
        else {
            return vec![];
        };
        use sha2::{Digest, Sha256};
        q[2] = json!(hex::encode(Sha256::digest(b"")));
        return vec![
            json!({"example":[64,117,0,hex::encode(Sha256::digest(rows)),q]}),
            json!({"join":[64,117,"ordered_saved_replies[]"],"bounds":["disjoint","ascending","valid_grant_per_host"],"next":[1591,1592]}),
        ];
    }
    if key == "commit_events" {
        let src = json!([2, [[0, 1, [112]], [1, 0], [5, 1, [0, 1]], [5, 17, []]]]);
        let Ok(crate::agent::Reply::Json(spec)) = crate::target::lower(&src, None) else {
            return vec![];
        };
        return vec![
            json!({"example":[64,114,"a".repeat(64),spec[1],src,[30],7,[[0,1,3,1]],256],"plan":[45,"src2"]}),
            json!({"task":[1,7,[[64,114,{"1":[0]},{"1":[1]},{"1":[2]},{"1":[3]},{"1":[4]},{"1":[5]},{"1":[6]}]],[{"0":[0]}]],
                "approval":"host_sha256_exact_events_46","queries":["show",1510],"events":["show","lower_events"]}),
            emit(crate::book::fused::events::OP),
        ];
    }
    if key == "wtn_commit_events" {
        return vec![
            json!({"host":["existing_unsigned_ledger","independent_sha256(events46)","verb_subset","row_cap","byte_cap","read_subset","claim_range","bit8_single_clear_refute_receipt","bit16_statement_fault","known_names"],
            "schema":"bridge/protocol.json#/matched/event_commit","verb_bit":"1<<id","commands":"streams/target.json","authority":[]}),
        ];
    }
    if key == "commit_phases" {
        return vec![
            json!({
            "example":[64,113,"a".repeat(64),[[2,9,0,6],[5,9,20,3]],7,[[19,1,3,1]],134],
            "task":[1,5,[[64,113,{"1":[0]},{"1":[1]},{"1":[2]},{"1":[3]},{"1":[4]}]],[{"0":[0]}]],
            "queries":["show",1510],"events":["show","plan_writes"],"host_scope":["write_set","claim_range","mask[1]"]}),
            emit(crate::book::fused::PHASE),
        ];
    }
    if key == "phase_layout" {
        return vec![json!({"example":[64,115,"a".repeat(64),4,[[0,0,1,32768]]],
            "task":[1,3,[[64,115,{"1":[0]},{"1":[1]},{"1":[2]}]],[{"0":[0]}]]})];
    }
    if key == "phase_scan" {
        return vec![json!({
            "infer_spans":["show",1682],
            "mask":[[1,"phase_counts"],[2,"phases"],[4,"phase_runs"]],
            "span":"c(first+step*i) repeated weight, i=0..n-1",
            "singleton":"n=1 iff step=0","out":[64,112,["mask","positions","visits",["min","max"]],"frame_B","seal","frame_hex|null",false]})];
    }
    if key == "commit_scatter" {
        return vec![
            json!({
                "example":[64,104,"a".repeat(64),[[2,9,0,6],[5,9,20,3]],[[9],[9,20],[9],[65535]],200],
                "task":[1,4,[[64,104,{"1":[0]},{"1":[1]},{"1":[2]},{"1":[3]}]],[{"0":[0]}]]
            }),
            emit(crate::book::fused::MODE),
        ];
    }
    if key == "retained_commit" {
        return vec![json!({
            "wire":[64,101,"revision","writes","reads"],
            "args":["review","revision","writes","reads","grant"],
            "host":[[78,596],[101,1381]],"cost":1382,"objective":"response_bytes"
        })];
    }
    if key == "resale_totals" {
        return vec![json!({
            "host":["WTN_RESALE_EVIDENCE=1","wtn-trial","sum","resale"],
            "field":"resale_evidence","scope":"single_operator","v":1,
            "drop":["model","operator"],"authority":[],"consumption":false
        })];
    }
    if key == "cargo_footprint" {
        return vec![json!({
            "row":["state","files","allocated_B"],"offset":["total","eligible","root_other"],
            "pairs":[".fingerprint","build","incremental","deps","examples"],
            "layout":["generated","other"],"base":[1,14],"ttl_s":3600,
            "authority":[],"sweep":false
        })];
    }
    if key != "external_listed" {
        return Vec::new();
    }
    vec![
        json!({"first":["need","listed0","listed1","external0","external1"],
            "out":[65,6,"digest","summary|null","flags","same_cap","plan|null",false,false],
            "summary":[["up","down","equal"],"net_saved","unknown","omitted"],
            "flags":[[1,"absent"],[2,"unknown"],[4,"omitted"],[8,"increased"]]}),
        json!({"plan":[65,3,"needs64hex","names"],"hold_mask":7,"next":"quotes",
            "requires":["fresh_guard","fresh_quote_id","unchanged_scope"],
            "evidence":["sh","ci/record.sh","run","external"]}),
    ]
}

pub(super) fn details(n: &Node) -> Option<Value> {
    Some(match n.kind {
        Bridge(149..=153, 0) | Bridge(154, 3) => effects::wire(n.key),
        Wire(64) if effects::handles(n.key) => effects::wire(n.key),
        Wire(64) if n.key == "checked_plan" => json!({
            "wire":[64,116,"[name,args]*","max_frame_B","max_reply_B"],
            "out":[64,116,["step","frame_B","reply_B"],["frame_sha256","reply_sha256"],"program|null",false],
            "max":[512,262208,262144],"rule":"min_71_106_109_same_reply","bytes":"canonical_without_lf",
            "costs":1567,"authority":[],"dispatch":false}),
        Contract if n.key == "resident_choice" => json!({
            "query":["work","optimize"],"step_query":["work",["optimize","id"]],
            "compiler":[13,84,"dir","graph_sha256","gate_sha256","cpu_target","id","frame_B","reply_B"],
            "wire":"71_jsonl","append_1":"synthetic_rebuild","omit_id_caps":"replay_all","bytes":"including_lf","scope":"exact_resident_preview",
            "heap":1488,"cost":1482,"promote":false,"dispatch":false}),
        Wire(64) if n.key == "payout_positions" => json!({
            "wire":[64,111,"snapshot","names","receipts","claims","cap_B"],
            "out":[64,111,"snapshot","slots",false],"max":[256,262144],
            "authority":[],"dispatch":false,"hold":"mismatch_or_over_budget"}),
        Wire(64) if n.key == "indexed_batch" => json!({
            "wire":[64,109,"step_id","unique_count","row_refs","unique_args","max_reply_B"],"out":[71,"distinct","ordered_results"],
            "max":[16,512,8192,262144],"dispatch":false,"authority":[],"plan":1481,"costs":1482,"heap":1488}),
        Wire(64) if n.key == "indexed_plan" => json!({
            "wire":[64,110,"[name,args]*","max_wire_B"],"out":[64,110,["id","count","71_B","106_B","109_B|null"],"71|106|109|null",false],
            "choose":"min_wire_B_ties_71_106_109","batch":1480,"costs":1482,"heap":1488,"dispatch":false}),
        Contract if n.key == "heap_costs" => json!({
            "query":["work","heap"],"step_query":["work",["heap","id"]],"native":[13,76],
            "scope":"rust_global_alloc_requested","unit":"B","exact_replays":2,"release_delta":0,
            "time_and_rss":1482,"rss":false,"WTN_timed":false,"promote":false,"dispatch":false}),
        Contract if n.key == "resident_costs" => json!({
            "query":["work","resident"],"step_query":["work",["resident","id"]],"native":[13,75,"1|step?"],
            "method":"block_decode_eval_encode_compare","pairs":31,"limit_bp":300,"WTN_timed":false,"dispatch":false}),
        Wire(64) if n.key == "retained_page" => {
            json!({"wire":[64,108,"scope","[order,visible_hex]*","max_items_B"],
            "out":[64,108,"{items,bytes,count,next_index}|{hold}",false],"authority":[],"dispatch":false,"retry":false,
            "grant":"pin_and_head_and_witness","alias":"first_visible_local","budget":"compact_items_array"})
        }
        Wire(64) if n.key == "column_plan" => json!({
            "wire":[64,107,"[name,args]*","max_wire_B"],"out":[64,107,
                ["id","fixed_mask","count","71_B","106_B"],"71|106|null",false],
            "choose":"shorter_request_ties_71","same_step":true,"batch":1466,"costs":1468}),
        Wire(64) if n.key == "column_batch" => json!({
            "wire":[64,106,"id","fixed_mask","fixed","dynamic_rows","max_reply_B"],
            "out":[71,"distinct","ordered_results"],"bit0":"arg0","max":[16,512,262144],
            "scope":"pure_preview","authority":[],"dispatch":false,"plan":1467}),
        Contract if n.key == "column_costs" => json!({
            "query":["work","columns"],"step_query":["work",["columns","id"]],
            "method":"prepared_71_vs_106","pairs":31,"WTN_timed":false,"dispatch":false}),
        Wire(64) if n.key == "epoch_batch" => json!({
            "wire":[64,105,"roots:[view,rev,rows]*","[step_id,...args]*","max_reply_B"],
            "out":[64,105,"ordered_results",false],"max":[16,256,65536],"rows_per_root":256,
            "scope":"one_host_view","authority":[],"dispatch":false,"costs":1456}),
        Contract if n.key == "epoch_costs" => json!({
            "query":["work","trials"],"step_query":["worth","wtn-zyme#reader_isolation.<step>"],
            "arms":["wtn.snapshot+scalar", [103,105]],"pairs":31,"limit_bp":300,"dispatch":false,
            "sample":["wtn-zyme-source",13,70,"step_id?"],"bins":["WTN","ZYME_BRIDGE","ZYME_METER"]}),
        Contract if n.key == "commit_scatter_costs" => json!({
            "query":["work","fused"],"boundary":"prepared_frame","compile":"separate",
            "compare":["wtn-zyme-source",13,72,"train|holdout|advance|large?"],"bins":["WTN","ZYME_PREVIOUS","ZYME_BRIDGE","ZYME_METER"],
            "arms":["wtn.add+snapshot",76,104],"pairs":31,"limit_bp":300,"dispatch":false}),
        Wire(64) if n.key == "commit_scatter" => json!({
            "wire":[64,104,"pre_revision","job?","events_or_inputs","[actor,cursor?]*","frame_hex_budget_B"],
            "out":[64,[104,3,"pre_revision","seal"],["writes","debit","reads","keys","frame_B"],"frame_hex|null",false],
            "max":[65536,65536,256],"host":1443,"dispatch":false,"retry":false}),
        Bridge(104, 3) => json!({
            "bridge":104,"argv":[104,"dir","rev_hex","seal","scope3..."],"compile":1442,"stdin":"unhex(frame_hex)",
            "out":["added_lf","balance_jsonl"],"scope":"retained_after_commit","stale":19,
            "uncertain":[21,"reconcile"],"schema":"bridge/protocol.json#/matched/fused",
            "evidence":["work","fused"],"dispatch":false,"retry":false}),
        Wire(64) if n.key == "event_recovery" => json!({
            "wire":[64,117,"before_B","host_approved_sha256","request114_cap0"],"also":[128,1750],"program":[131,1790],"matrix":[136,1870],"snapshot":[142,1940],
            "out":[64,117,"key","plan",false],"plan":[117,1,"windows[]"],
            "window":["before_B","append_B","pre_revision","seal114","approved_sha256"],
            "max":[1024,67108864,262144],"authority":[],"dispatch":false,"retry":false}),
        Bridge(117, 0) => json!({"argv":[117,"dir","independent_host_key","max_ledger_B"],
            "stdin":"plan","out":[117,"key","states[]","observed_revision","ledger_B","scan_B","flags"],
            "states":["unchanged","at_head","followed","unknown"],"issuer":"trusted_host","read_only":true,
            "attribution":null,"durability":null,"dispatch":false,"retry":false,"costs":1592}),
        Contract if n.key == "event_recovery_costs" => json!({"query":["work","event_recovery"],
            "pairs":31,"limit_bp":300,"arms":["individual","joined"],"WTN_timed":false,
            "evidence":[13,86],"dispatch":false,"retry":false}),
        Wire(64) if matches!(n.key, "commit_windows" | "commit_window_program") => {
            history::window_spec(n.key == "commit_window_program")
        }
        Wire(64) if n.key == "commit_events" => json!({
            "wire":[64,114,"pre_revision","key45","src2","params","mask","spans","frame_hex_budget_B"],
            "out":[64,[114,3,"pre_revision","seal"],["writes","verbs","positions","visits","frame_B"],"frame_hex|null",false],
            "max":[4096,1048576,512,32768],"host":1531,"dispatch":false,"retry":false}),
        Bridge(114, 3) => {
            json!({"argv":[114,"dir","pre_revision","seal","approved_sha256","verbs","row_cap","byte_cap","read_mask","claim_min","claim_max"],
            "compile":1530,"costs":1532,"stdout":["wtn.add_lf","phase.stdout"],
            "stale":19,"refused":[26,"statement_1based","bit16:wtn.fault_lf"],"uncertain":[21,"reconcile"],"observe":1590,"dispatch":false,"retry":false})
        }
        Contract if n.key == "event_commit_costs" => {
            json!({"query":["work","event_commit"],"arms":["wtn.add+snapshot",114],
            "boundary":"prepared_frame","compile":"separate","pairs":31,"limit_bp":300,"dispatch":false,
            "compare":["wtn-zyme-source",13,81],"bins":["WTN","ZYME_BRIDGE","ZYME_METER"]})
        }
        Wire(64) if n.key == "commit_phases" => json!({
            "wire":[64,113,"pre_revision","job?","events_or_inputs","mask","[first,step,n,weight]*","frame_hex_budget_B"],
            "out":[64,[113,3,"pre_revision","seal"],["writes","debit","positions","visits","frame_B"],"frame_hex|null",false],
            "max":[65536,512,32768],"host":1521,"dispatch":false,"retry":false}),
        Bridge(113, 3) => json!({"bridge":113,"argv":[113,"dir","pre_revision","seal","scope3..."],
            "compile":1520,"stdin":"unhex(frame_hex)","out":["added_lf","phase.stdout"],
            "snapshot":"retained_post","writes":[2,3,4,5,6,7],"ids":"a|c+decimal_u16","unsupported":26,
            "stale":19,"uncertain":[21,"reconcile"],
            "schema":"bridge/protocol.json#/matched/phase_commit","costs":1522,"dispatch":false,"retry":false}),
        Contract if n.key == "phase_commit_costs" => {
            json!({"query":["work","phase_commit"],"arms":["wtn.add+snapshot",[72,112],113],
            "boundary":"prepared_frame","compile":"separate","pairs":31,"limit_bp":300,"dispatch":false,
            "compare":["wtn-zyme-source",13,80],"bins":["WTN","ZYME_BRIDGE","ZYME_METER"]})
        }
        Wire(64) if n.key == "phase_layout" => json!({
            "wire":[64,115,"rev_hex","mask","[first,step,n,weight]*"],
            "out":[64,115,"seal","mask",["positions","visits"],["mode","run_cap","initial_dense_B"],false],
            "modes":["counts","flat","runs","adaptive"],"compile":1510,"costs":1551,
            "dispatch":false}),
        Contract if n.key == "phase_layout_costs" => json!({
            "query":["work","phase_layout"],"compare":["wtn-zyme-source",13,82],"bins":["WTN","ZYME_BRIDGE","ZYME_METER","ZYME_HEAP"],
            "replay":"prepared_frame","pairs":31,"limit_bp":300,
            "process":["wtn.snapshot",112],"heap":["2e15fda","current"],"dispatch":false}),
        Contract if n.key == "pair_storage" => json!({
            "query":["work","pair_storage"],"decode":["wtn-zyme-source",13,83,"receipt","table?","index?"],
            "tables":["columns","resident"],"output":["index","order","a_ns","a_B","b_ns","b_B"],
            "units":["ns","B"],"authority":[],"dispatch":false}),
        Wire(64) if n.key == "phase_scan" => json!({
            "wire":[64,112,"rev_hex","mask","[first,step,n,weight]*","frame_hex_budget_B"],
            "example":[64,112,"a".repeat(64),7,[[65535,-2,32768,1]],90],
            "task":[1,4,[[64,112,{"1":[0]},{"1":[1]},{"1":[2]},{"1":[3]}]],[{"0":[0]}]],
            "max":[512,32768,65535],
            "host":1511,"dispatch":false,"retry":false}),
        Bridge(112, 0) => json!({"bridge":112,"argv":[112,"dir","seal","claim_min","claim_max"],
            "compile":1510,"stdin":"unhex(frame_hex)","out":"wtn.snapshot.jsonl",
            "scope":"read_only_exact_revision","stale":19,"schema":"bridge/protocol.json#/matched/phase",
            "evidence":["work","phase"],"dispatch":false,"retry":false}),
        Contract if n.key == "phase_costs" => {
            json!({"query":["work","phase"],"arms":["wtn.snapshot",112],
            "boundary":"prepared_frame","compile":"separate","pairs":31,"limit_bp":300,"dispatch":false,
            "compare":["wtn-zyme-source",13,79],"bins":["WTN","ZYME_BRIDGE","ZYME_METER"]})
        }
        Contract if n.key == "scatter_costs" => json!({
            "query":["work","scatter"],"boundary":"prepared_frame","compile":"separate",
            "arms":["wtn.snapshot","text","103"],"pairs":31,"limit_bp":300,"dispatch":false}),
        Wire(64) if n.key == "scatter_reads" => json!({
            "wire":[64,103,"ledger_sha256","[actor,cursor?]*","frame_hex_budget_B"],
            "example":[64,103,"a".repeat(64),[[1],[65,0],[1],[1],[65,0],[65535,65535]],128],
            "task":[1,3,[[64,103,{"1":[0]},{"1":[1]},{"1":[2]}]],[{"0":[0]}]],
            "out":[64,103,"rows","unique","frame_B","seal","frame_hex|null",false],
            "max":[65536,256],"host":1433,"dispatch":false,"retry":false}),
        Bridge(103, 0) => json!({
            "bridge":103,"argv":[103,"dir","seal"],"optional":["actor_min","actor_max"],
            "compile":1432,"stdin":"unhex(frame_hex)","out":"balance_jsonl",
            "scope":"read_only_exact_revision","stale":19,"schema":"bridge/protocol.json#/matched/scatter",
            "evidence":["work","scatter"],"dispatch":false,"retry":false}),
        Tool if n.key == "parallel_work" => {
            json!({"entry":["api","parallel"],"checks":["work",["affected","repo/path"]],"costs":["work","costs"],"authority":[],"dispatch":false,"promote":false})
        }
        Tool if n.key == "tool_match" => {
            json!({"call":"task","args":["match","terms|name|plan"],"reuse":"exact_plan","review":["terms","similar_shape"],"dispatch":false})
        }
        Tool if n.key == "session_start" => {
            json!({"entry":[52],"window":64,"recent":4,"scope":"session","search":{"q":"?term"},"via":{"q":"?+terms","limit":3,"row":["id","key","state","kind","edge|task|unverified|null","inspect|lookup"],"preview":["?+create wtn demand","omit_commit_revision_and_retain"],"dispatch":false},"before_create":["task","match"]})
        }
        Tool if n.key == "native_matrix" => {
            json!({"argv":["wtn-zyme-source",13,"71|22","0=matrix|1=gate|2=proof"],"dispatch":false})
        }
        Tool if n.key == "advance_batch" => {
            json!({"argv":["wtn-zyme-source",12,0],"query":["work","advance"],"network":"read_only","dispatch":false})
        }
        Wire(64) if n.key == "retained_scope" => json!({
            "wire":[64,102,"revision","writes","reads","grant|null"],"words":603,
            "task":crate::agent::context::tasks::retained_commit(false)?,
            "out":[64,"binding","counts","need","missing|null"],"next":1380,
            "grant":false,"dispatch":false,"retry":false}),
        Wire(64) if n.key == "retained_commit" => json!({
            "review":1379,
            "task":crate::agent::context::tasks::retained_commit(true)?,
            "dispatch":false,"retry":false}),
        Bridge(101, 3) => json!({
            "bin":"wtn-zyme-program","argv":[101,"dir","revision","seal","scope10..."],
            "compile":1380,"scope":1379,"out":["added_lf",1359],"read":[1360,1372],
            "schema":"bridge/protocol.json#/matched/retained","effect":3,"host_only":true,
            "uncertain":[21,"reconcile"],"dispatch":false,"retry":false}),
        Wire(62) if n.key == "retained_costs" => json!({
            "wire":[62,19,"observations"],"lookup":["batch","retained",2048],
            "arms":["wtn.add+snapshot",78,"101+99"],"pairs":31,"limit_bp":300,
            "scope":"fresh_synthetic","dispatch":false,"retry":false,"promote":false}),
        Wire(64) if n.key == "period_reads" => json!({
            "wire":[64,98,"count","pattern"],"example":[64,98,5,[[1],[65,0],[65535,65535]]],
            "task":[1,2,[[64,98,{"1":[0]},{"1":[1]}]],[{"0":[0]}]],
            "out":[64,98,"mode","count","period","frame77_hex",false],
            "host":[[77,1196],[98,1359]],"optimize":"response_bytes","dispatch":false}),
        Bridge(98, 0) => json!({
            "bridge":98,"argv":[98,"dir"],"optional":["min","max"],"compile":1358,
            "stdin":"unhex(frame77_hex)","schema":"ci/period.json#/contract","window":1360,"prefix":1372,
            "scope":"read_only","retry":false,"dispatch":false}),
        Bridge(99, 0) => json!({
            "bridge":99,"argv":[99,"offset","take","limit_B"],"input":1359,
            "max":[65536,8388608],"schema":"ci/period.json#/contract",
            "out":"balance_jsonl","validation":"frame_only","authority":[],"retry":false,"dispatch":false}),
        Bridge(100, 0) => json!({
            "bridge":100,"argv":[100,"offset","budget_B"],"input":1359,
            "budget_B":[16,8388608],"out":[100,1,"take:u32le","bytes:u32le","next:u32le","need:u16le","rows"],
            "stop":"need=0","resume":"next","min_B":"16+need","header_B":16,
            "scope":"same_frame","lookup":["batch","period",2048],"authority":[],"dispatch":false,"retry":false}),
        Wire(62) if n.key == "period_costs" => json!({
            "wire":[62,18,"cycle[0]","period"],"source":"8.json","lookup":["batch","period",2048],
            "pairs":31,"limit_bp":300,"metrics":["serial_elapsed_ns","max_child_peak_rss_B"],
            "wire_choice":"response_bytes","dispatch":false,"retry":false,"promote":false}),
        Wire(62) if n.key == "resale_totals" => json!({
            "wire":[62,17,["model_totals"],"operator_total"],"groups":[0,512],
            "out":[62,17,"groups",["both","first_only","second_only","neither","unknown"],
                ["failed","invalid","void"],"unverified",false],"dispatch":false}),
        Wire(62) if n.key == "cargo_footprint" => json!({
            "argv":[21,4],"wire":[62,16,"rows27"],"profiles":[1,14],
            "out":[62,16,"enrolled","debug","release",false],
            "profile":["state","[files,allocated_B,idle_files,idle_B,[top_row,B]?]?"],
            "state":["missing","recent","busy","idle",null,"unsafe","unknown"],
            "basis":"unshared_blocks","dispatch":false}),
        Wire(65) if n.key == "external_listed" => json!({
            "wire":[65,6,["needs64hex","deals64hex"],"cap","diff.external_listed|null"],
            "source":["needs","diff","external_listed"],"scope":"listed_less_owned",
            "max":[50,1000000000],
            "authority":[],"dispatch":false,"retry":false}),
        Wire(71) if n.key == "stream_bundle" => json!({
            "wire":[71,"rows"],"scope":"pure_ordered_preview","argv":[0],
            "prefix":"[71,[","fallback":"typed","rows":[1,512],"bytes":[262144,262144],
            "reply":"atomic","comparison":[62,15],"refs":false,"dispatch":false,"retry":false}),
        Wire(62) if n.key == "stream_costs" => json!({
            "wire":[62,15,"samples"],"lookup":["batch","stream",2048],
            "scope":"same_batch_bytes","argv":[[22],[0]],"choice":"index_per_subject",
            "subjects":["all","shared","single"],"pairs":31,"limit_bp":300,"dispatch":false}),
        Wire(55) if n.key == "ci_recent" => json!({
            "wire":[55,5,"scope688","observation688","history|null"],"ttl_s":3600,
            "history":["key","created_s","start_s","checked_s","sha256x4"],
            "out":[55,5,"request688","result688","renewed",false],"measurements_reused":0,"dispatch":false}),
        _ => return None,
    })
}
