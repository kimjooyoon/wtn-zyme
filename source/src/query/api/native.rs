use crate::{Value, json};
mod snapshots;
pub(super) fn append(entries: &mut Vec<Value>) {
    let work = |name: &str, cost: &str| json!(["work", name, cost]);
    snapshots::append(entries);
    entries.extend(crate::native::duel::cover::api());
    entries.extend(crate::advance::repeat::api());
    entries.extend([
        json!(["native",[13,108],"cost.test route_check stages limits elapsed_ns peak_rss_B","plan"]),
        json!(["native",[13,108,"queue"],"queue.jsonl stdin <=4096 B open exit peak RSS ms outside children 178 ledger.duel [13,68] 179 ledger.review 180 ledger.forecast","diagnostic_only"]),
        json!(["native",[13,108,"queue-branch|queue-main"],"complete trial graph suite including ledger spans 178..180","verify_only"]),
        json!([
            "native",
            [12, 6, "main_sha", "run", "new_dir"],
            "verified_snapshot offline graph, independent ML-DSA-87 approval required for MCP",
            "host_only"
        ]),
        json!(["native",[17,88],"pq_custody",wtn_zyme::checkpoint::custody_contract()]),
        json!(["native",[17,88,3],"pq_cutover image_manifest",wtn_zyme::checkpoint::cutover_contract()]),
        json!(["native",[17,87],"mcp_release",crate::mcp_release::policy()]),
        json!([
            "native",
            [
                13,
                60,
                "graph",
                "plan",
                "run",
                "attempt",
                "graph_sha256",
                "observations?"
            ],
            "verify gated graph stages",
            "host_only"
        ]),
        json!([
            "native",
            [13, 61, "directory"],
            "checkpoint model proof and task map",
            "host_only"
        ]),
        json!([
            "native",
            [13, 62, "[graph,head]?"],
            "pinned source refs",
            "host_only"
        ]),
        json!(["native", [13, 63, "gate"], "decision proof", "host_only"]),
        json!(["native", [13, 64], "restart proof", "host_only"]),
        json!([
            "native",
            [13, 65, "run|emit", "directory"],
            "synthetic fixture parity",
            "host_only"
        ]),
        json!(["native", [13, 62, "wtn"], "pinned WTN source", "host_only"]),
        json!([
            "native",
            [13, 68, "graph", "run", "attempt", "root?"],
            ["receipt", [68, 1, "decoded_B", "sha256", "zlib_hex"]],
            ["wire_B", "decoded_B", crate::native::duel::RECEIPT_LIMITS],
            ["read", 67, 69, 83],
            "temporary_only"
        ]),
        json!([
            "native",
            [13, 66, "file", "append?"],
            "original parity",
            "host_only"
        ]),
        json!([
            "native",
            [13, 89],
            "preview_group preview_window three arms shared candidate exact bytes",
            "temporary_only"
        ]),
        json!([
            "native",
            [13, 87],
            "preview_group probe pinned synthetic inputs and paired prepared programs",
            "temporary_only"
        ]),
        json!([
            "native",
            [
                13,
                88,
                "dir",
                "graph_sha256",
                "gate_sha256",
                "platform",
                "family",
                "program_B",
                "reply_B",
                "1:fixture|2:stdin_rows|3:fixture_rows|omit:stdin"
            ],
            "preview_group default exact 71 JSONL stdin, preview_rows [76,pin,page0,row0,take,cap_B] after pinned header",
            [13,88,4,"preview_rows_fixture_oracle"],
            "no_dispatch"
        ]),
        json!([
            "native",
            [13, 90],
            "event_history pinned WTN snapshots vs approved cuts final ledger",
            "event_pick exact ordered subset at approved cuts vs matching WTN prefixes",
            "temporary_only"
        ]),
        json!([
            "native",
            [13, 86],
            "event_recovery WTN add snapshot controls and paired read only observation windows",
            "temporary_only"
        ]),
        json!([
            "native",
            [13, 82],
            "phase_layout WTN snapshot bytes measured heap paired release",
            "temporary_only"
        ]),
        json!([
            "native",
            [13, 95],
            "phase_reduce phase_index 125 WTN snapshot 112 matched ledger costs",
            "temporary_only"
        ]),
        work("phase_reduce", "phase_counts prepared cold WTN snapshot vs 125 exact revision"),
        work("phase_index", "phase_counts same frame 112 vs 125 paired cold time RSS"),
        work("phase_ranges", "WTN vs 125 phases phase_runs prepared time RSS"),
        work("phase_ranges_index", "112 vs 125 phases_train phases_holdout runs_train runs_holdout"),
        json!([
            "native",
            [13, 97],
            "phase_batch 127 WTN snapshot mixed range union",
            "temporary_only"
        ]),
        json!([
            "native",
            [13, 98],
            "event_windows 128 WTN add snapshot atomic commit ordered poststate",
            "temporary_only"
        ]),
        work(
            "event_windows",
            "event apply window grant rejection receipt byte equivalence time RSS no retry",
        ),
        json!([
            "native",
            [13, 99],
            "event_resume 129 WTN prefix snapshots vs archived window views",
            "temporary_only"
        ]),
        work(
            "event_resume|[event_resume,117_key]",
            "120 verified approval-bound poststates from one final ledger, no ack or writes",
        ),
        work(
            "phase_batch",
            "phase_counts mixed widths ordered duplicates WTN cold time RSS compile bytes",
        ),
        json!([
            "native",
            [13, 102],
            "event_program exact add and retained read vs WTN and 128 shared oracle",
            "temporary_only"
        ]),
        work(
            "event_program",
            "131 bound directory, no retry, inspect 117 and 120",
        ),
        json!([
            "native",
            [13, 100],
            "phase_ingest 138 original WTN snapshot input, stream compilation included",
            "temporary_only"
        ]),
        work("phase_source","140 same stdin phase_counts phases phase_runs, pairs {counts|phases|runs|mixed}_{train|holdout}, approval required"),
        json!(["native",[13,79],"phase_source same WTN input and prepared frame comparison","temporary_only"]),
        json!(["native",[13,79,1],"phase_ranges WTN 112 125 ordered reverse weighted cold RSS","temporary_only"]),
        work(
            "phase_ingest",
            "same stdin as WTN, 127 and 130 share the WTN observation, elapsed_ns peak_bytes",
        ),
        json!([
            "native",
            [13, 100],
            "phase_program 130 shares one WTN snapshot per pair with 127",
            "temporary_only"
        ]),
        work(
            "phase_program",
            "ordered range IR exact bytes vs 127 WTN costs separate grants",
        ),
        json!([
            "native",
            [13, 107],
            "event_matrix 136 commit and recover 120 with 137 vs WTN add and MCP phases",
            "temporary_only"
        ]),
        work(
            "event_matrix",
            "paired elapsed sum max RSS; 137 prepare time and 120 resume separate",
        ),
        json!([
            "native",
            [13, 106],
            "phase_matrix 135 WTN numbered windows MCP vs binary",
            "temporary_only"
        ]),
        work(
            "phase_matrix",
            "prepared inputs separate compile_ns paired elapsed_ns and peak_bytes",
        ),
        json!([
            "native",
            [13, 105],
            "phase_patch edit read phase_refresh receipt rebind",
            "temporary_only"
        ]),
        work(
            "phase_patch",
            "paired rebind selector and compiler ns heap_B",
        ),
        work(
            "phase_refresh",
            "139 vs prior selected receipt route ns heap_B",
        ),
        json!([
            "work",
            ["phase_rebind", ["ref", "row", 4], "revision", "reply_B"],
            "phase_refresh receipt path [ref,row] or [ref,row,4]"
        ]),
        json!([
            "work",
            ["phase_rebind", "ref", "row", "revision", "reply_B"],
            "verified scoped task for unchanged prior read"
        ]),
        json!([
            "native",
            [13, 104],
            "phase_minimize minimum selector bytes and same compiler output",
            "temporary_only"
        ]),
        work(
            "phase_minimize",
            "expanded vs minimum 130 paired compiler time and peak heap with one-time 133 separate",
        ),
        work(
            "phase_pipeline",
            "shared expanded 130 vs minimum 132 excludes setup and task envelope",
        ),
        json!([
            "native",
            [13, 103],
            "phase_lowering 130 vs 132 compiler same IR and seal",
            "temporary_only"
        ]),
        work(
            "phase_lowering",
            "paired request ns and live heap only shared phase_program oracle",
        ),
        json!([
            "native",
            [13, 101],
            "phase_cursor 130 bounded merge vs expanded frame heap",
            "temporary_only"
        ]),
        work(
            "phase_cursor",
            "plan and snapshot peak allocator bytes excludes prepared input and RSS",
        ),
        json!([
            "native",
            [13, 96],
            "phase_sweep 126 WTN snapshot paired ordered windows",
            "temporary_only"
        ]),
        work(
            "phase_sweep",
            "rolling phase_counts vs WTN cold time RSS compile bytes",
        ),
        json!([
            "native",
            [13, 94],
            "phase_wire phase_reuse release compiler JSON timing peak allocated heap",
            "temporary_only"
        ]),
        work(
            "phase_wire",
            "ordered selector compiler eager vs typed stream 112 115 123",
        ),
        work(
            "phase_reuse",
            "124 sealed frame residual rebind break even setup",
        ),
        json!([
            "native",
            [13, 93],
            "phase_pack 123 ordered claims compiler selection WTN snapshot train holdout",
            "temporary_only"
        ]),
        work(
            "phase_pack",
            "phase_pack 123 ordered IDs inferred phase selectors WTN exact frame parity",
        ),
        json!([
            "native",
            [13, 83, "receipt", "[0:columns|1:resident,entry]?"],
            "replay exact ordered paired measurements",
            "local_read_only"
        ]),
        json!([
            "native",
            [13, 67, "1?|2 graph run attempt receipt"],
            "WTN ZYME delivery evidence and batch costs",
            "temporary_only",
            "no_promotion"
        ]),
        json!([
            "native",
            [13, 73, "1|step?"],
            "design or single pair all or 31 paired prepared step",
            "no_promotion"
        ]),
        json!([
            "native",
            [13, 74],
            "WTN MCP retained grants original page seal",
            "synthetic_sessions"
        ]),
        json!([
            "native",
            [13, 78],
            "formal.find checks staged WTN file combinations",
            "host_only"
        ]),
        json!([
            "native",
            [13, 77],
            "paired payout positions WTN MCP read usage purchase replay_checks",
            "no_promotion"
        ]),
        json!([
            "native",
            [13, 76],
            "requested heap peak retained release",
            "no_promotion"
        ]),
        json!([
            "native",
            [13, 75, "1|step?"],
            "resident indexed preview pairs",
            "no_promotion"
        ]),
        json!([
            "native",
            [
                13,
                68,
                "graph",
                "run",
                "attempt",
                "build_dir? local only if absent"
            ],
            "WTN ZYME ZYME_BRIDGE ZYME_STAGE ZYME_METER ZYME_HEAP release matched ledger pairs",
            "temporary_only"
        ]),
        json!([
            "native",
            [
                13,
                69,
                "graph",
                "run",
                "attempt",
                "receipt",
                "previous_samples?"
            ],
            "replay paired ledger observations",
            "no_dispatch"
        ]),
        json!([
            "native",
            [13, "71|22", "matrix=0|gate=1|proof=2"],
            "batch stream",
            "host_only"
        ]),
        json!([
            "native",
            [13, 18, "pairs=1..31"],
            "queue enrollment paired timing identical pending snapshot",
            "temporary_only"
        ]),
        json!([
            "native",
            [13, "53=trial|57=trial_grid|54=preview|58=join"],
            "MCP synthetic verified protocol sessions",
            "host_only"
        ]),
    ]);
}
