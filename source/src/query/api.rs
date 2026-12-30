use crate::{Value, json};
mod native;

pub(super) fn catalog() -> Vec<(Value, String)> {
    let measured = "columns|resident|trial|phase_source|phase_ranges|phase_ranges_index";
    let mut entries = vec![
        json!([
            "work",
            "claim_build|[claim_build,receipt_sha256]",
            "claim Cargo reuse compiler library reference rebuilds elapsed peak evidence"
        ]),
        json!([
            "work",
            "push_range|[push_range,index0]",
            "55 8 verified push before to exact head, ordered parents, changed files and original build"
        ]),
        json!([
            "work",
            "original",
            "WTN reference build checked pair cache age prior artifact pin proof time peak always remeasure"
        ]),
        json!([
            "work",
            "optimize|[optimize,id]",
            "resident route held fallback 71 106 109 exact WTN input gate heap costs"
        ]),
        json!([
            "native",
            [
                13,
                84,
                "dir",
                "graph_sha256",
                "gate_sha256",
                "target",
                "id",
                "code_B",
                "reply_B"
            ],
            "optimize compile bound 71 JSONL, append 1 to rebuild synthetic source, omit id+caps to replay all"
        ]),
        json!([
            "work",
            ["pairs", measured, "id", "index0?"],
            "paired source raw ns peak_B"
        ]),
        json!([
            "work",
            [
                "pairs",
                "phase_layout|phase_pack|phase_wire|phase_reuse|phase_reduce|phase_index|phase_sweep|phase_batch|phase_program|phase_ingest|phase_lowering|phase_minimize|phase_pipeline|phase_patch|phase_refresh|phase_matrix|event_commit|event_windows|event_program|event_matrix|event_snapshot|event_stage|stage_compile|event_session|session_split|event_recovery|event_history|event_pick|event_resume|history_join",
                "train|holdout",
                "index0?"
            ],
            "paired observations in original order ns peak_B"
        ]),
        json!([
            "work",
            ["pairs", "preview_group|preview_window", "family", "index0?"],
            "resident prepared Zyme pages vs 118 block ns peak_B"
        ]),
        json!([
            "jsonl",
            ["op", "key|null", "128..4096 B?", "next?"],
            ["query", "n", "next", "rows"]
        ]),
        json!(["lookup", "id|token|field", "current+target+historical"]),
        json!([
            "preview",
            "exact_id|task|[id,args]|[id,null,field]",
            "field=inputs|result|seal",
            "pure_no_dispatch"
        ]),
        json!([
            "work",
            "workers=1..32|[workers,lane,ticket]|id|checks|pins|versions|advance",
            "single_owner_per_family",
            "one_check_per_file"
        ]),
        json!([
            "work",
            "advance",
            "CI GitHub Actions native verify merge historical replay",
            "read_only"
        ]),
        json!([
            "work",
            "ledger",
            "paired WTN add snapshot latency peak RSS thresholds read-only"
        ]),
        json!([
            "work",
            "columns|[columns,id]|resident|[resident,id]|heap|[heap,id]",
            "cold 71 vs selected 106 or 110, warm min 71+106 vs min 71+106+109"
        ]),
        json!([
            "work",
            "scale",
            "WTN add snapshot adaptive paired 18432 24576 cargo peak RSS phases no dispatch"
        ]),
        json!([
            "work",
            "phase_layout",
            "phase_layout 115 snapshot adaptive runs memory exact heap peak WTN timing poststate"
        ]),
        json!([
            "work",
            "pair_storage",
            "observed pair min delta lossless peaks timing column_costs resident_costs source 13 83"
        ]),
        json!([
            "work",
            "preview_window|[preview_window,family]",
            "118 exact grouped input retained vs window region costs per family"
        ]),
        json!([
            "work",
            "preview_group|[preview_group,family]",
            "preview_rows|[preview_rows,family]",
            "119 ordered preview pages prepared vs 118 timing RSS heap wire no grant"
        ]),
        json!([
            "work",
            "event_history|[event_history,117_key]",
            "event_pick|[event_pick,121_key]",
            "120 pinned WTN prefix snapshots, exact synthetic ticket to case and pairs or untimed"
        ]),
        json!([
            "work",
            "event_recovery",
            "117 uncertain write observation exact approved windows individual vs joined no retry"
        ]),
        json!([
            "work",
            "event_commit",
            "commit_events 114 typed statements full WTN lifecycle atomic approval retained phase cost"
        ]),
        json!([
            "work",
            "phase_commit",
            "commit_phases 113 vs 72 + 112 vs WTN add snapshot retained atomic ledger revision"
        ]),
        json!([
            "work",
            "phase",
            "phase_scan 112 phase_counts phases phase_runs claim range paired WTN snapshot peak RSS"
        ]),
        json!([
            "work",
            "scatter",
            "compiled irregular snapshot 103 ordered balance revision paired WTN 73 75"
        ]),
        json!([
            "work",
            "fused",
            "add snapshot WTN 76 104 precondition retained commit text binary no retry"
        ]),
        json!([
            "work",
            "gather",
            "snapshot cursor reuse WTN 73 75 shared reference active canceled read-only"
        ]),
        json!([
            "work",
            "lookup|[lookup,id]|[lookup,find,prefix]|[lookup,affected,paths]",
            "pinned WTN MCP symbols and formal file candidates no skip"
        ]),
        json!([
            "work",
            "restart|[restart,id]",
            "WTN add snapshot receipts reopens synthetic cut points feedback flow restore no retry"
        ]),
        json!([
            "work",
            "trials",
            "paired task admission",
            "id hold pairs spread_bp worth"
        ]),
        crate::plan::screen::api(),
        crate::plan::admission::api(),
        json!([
            "work",
            "gaps|[gaps,family]",
            "pending ranked evidence gaps missing implementations comparisons holds consume verified CI only"
        ]),
        json!([
            "work",
            ["spread", "id"],
            "paired elapsed_ns peak_bytes extrema original sample index raw paths"
        ]),
        json!([
            "work",
            ["affected", "repo/path..."],
            "parallel dedup suggested checks",
            "no_skip"
        ]),
        json!([
            "work",
            ["mask", "repo/path..."],
            "parallel affected checks 64 bit hex",
            "sorted unique path index 0=lsb"
        ]),
        json!([
            "work",
            ["resume", "refill_cursor", "[lane,group][]"],
            "parallel acknowledged groups only",
            "no_global_lease"
        ]),
        json!([
            "work",
            [
                "refill",
                "epoch",
                "workers=1..32",
                "finished_groups[]",
                "[lane,group][]"
            ],
            "parallel resume idle workers",
            "advisory"
        ]),
        json!([
            "work",
            "costs",
            "parallel epoch and pending rank order",
            "batch items"
        ]),
        json!([
            "work",
            [
                "pack",
                "workers=1..32",
                "epoch",
                "cost_ns[] in pending order"
            ],
            "parallel lanes",
            "estimate_only"
        ]),
        json!([
            "work",
            ["speed", ["epoch", "before", "after"], "..."],
            ["work_sha256", "out_sha256", "ns", "checks"],
            "parallel paired wall including queue",
            "unverified"
        ]),
        json!([
            "work",
            ["frontier", "workers=1..32"],
            "parallel concurrency bound",
            "unit_cost_only"
        ]),
        json!([
            "work",
            ["scope", "[workers,lane,ticket]", "optional_changed_paths[]"],
            "parallel fixture and test ownership",
            "outside_hold",
            "advisory"
        ]),
        json!(["work",["handoff","state",["worker","group"],"optional_changed_paths[]"],
                    "state=refill|resume receipt","parallel active scope","relative_paths",
                    [{"lane":"worker","group":"group","paths":"count","advisory":true,"dispatch":false,"exclusive":false},["path","id","lines"]],
                    ["within",["worker","group"],"count","advisory","no_skip"],["hold","outside_scope","bad"]]),
    ];
    native::append(&mut entries);
    entries.extend(crate::change::api());
    entries.extend([
        json!(["feature|why|worth", "target_id"]),
        json!(["next", "outcome|goal|family|target?", "design_only"]),
        json!([
            "forecast",
            ["target_id", "before", "after"],
            [
                "calls",
                "input_bytes",
                "elapsed_ns",
                "peak_bytes",
                "decision_errors"
            ],
            "or fixed [calls,input_bytes,decision_errors] before timing",
            "no_promotion"
        ]),
        json!([
            "checkpoint",
            "null=active|10..100",
            ["id", "state", "outcome"]
        ]),
        json!([
            "batch",
            "null=summary|groups|items|missing|checks|schedule|evidence|costs|fold|cycle|period|retained|coverage|bundle|stream",
            "unique_unverified",
            "10%=report"
        ]),
        json!([
            "schedule",
            [
                "if_accepted",
                "remaining",
                "minimum",
                "size",
                "through",
                "mode"
            ]
        ]),
        json!(["terms", "prefix|[field,prefix]"]),
        json!(["milestones|criteria|samples"]),
        json!([
            "argv",
            ["HEAD", "index", "ci", "report", "partition"],
            "repo..."
        ]),
        json!([
            "where",
            "symbol|repo#feature",
            ["repo/path", "first", "last"]
        ]),
        json!(["slice", ["repo/path", "first", "last"], 400]),
        json!(["route", ["from", "to"]]),
        json!(["links|impact", "repo/path|repo#feature"]),
        json!([
            "cases",
            ["repo/path", "line?"],
            ["manifest#row", "relation", "span"]
        ]),
        json!(["copies", "repo/path?", "review"]),
        json!(["repos|hold|open|changed|large|file"]),
        json!([
            "counts",
            ["current", "planned", "remaining", "total", "historical"]
        ]),
        json!(["features", "repo#id prefix?", ["id", "kind", "stage?"]]),
        json!([
            "plan",
            [
                "stage",
                "first_family",
                "in_progress",
                "targets",
                "done",
                "planned"
            ]
        ]),
        json!(["goals", ["planned", "in_progress", "done"]]),
        json!(["choose",["goal|family",{"goal":"resume","known":["wtn#reconcile"]}],"development_only"]),
        json!([
            "roadmap",
            "goal|stage|id_prefix|io|state",
            ["id", "state", "stage", "goal"]
        ]),
        json!(["spec|example", "family_id"]),
        json!(["probe", "family_id|[family_id,sample]", "synthetic_only"]),
        json!(["metric", "key"]),
        json!([
            "outcomes",
            "goal?",
            ["id", "goal", "deliverable", "state_counts"]
        ]),
        json!(["outcome", "id"]),
        json!(["find",{"term":["receipt","scope"],"reference":"wtn#reconcile"},"exact_intersection",
                    ["term","goal","family","outcome","input","output","metric","reference","needs","decision","gain","lower","state?","ready?","checkpoint=active|10..100"]]),
        json!(["mcp", [17, "62.json", "sha256"], "zyme_graph"]),
        json!(["stage", "10..100", ["metric", "op", "limit", "unit"]]),
        json!([
            "emit",
            [7, "62.json", "sha256"],
            "diff",
            [9, "old", "sha256", "new", "sha256"]
        ]),
        json!(["worktree", "graph=>common owner", "duplicate=>hold"]),
        json!(["index", [6], "stdout", [20, "emit", "ci/order.json"]]),
        json!([
            "replay",
            [5, "62.json", "sha256"],
            ["sh", "ci/record.sh", "run", "sources"],
            "no_slice"
        ]),
        json!([
            "partition",
            "stdin",
            ["path", "sha256", ["name", "first", "last"]],
            "stdout",
            "no_write"
        ]),
    ]);
    for op in crate::tool::OPS {
        if !entries.iter().any(|r| {
            r[0].as_str()
                .is_some_and(|key| key.split('|').any(|k| k == *op))
        }) {
            entries.push(json!([op]));
        }
    }
    entries
        .into_iter()
        .map(|v| {
            let index = v.to_string().to_ascii_lowercase();
            (v, index)
        })
        .collect()
}
