use crate::{Value, json};
pub(super) fn append(entries: &mut Vec<Value>) {
    let work = |name: &str, cost: &str| json!(["work", name, cost]);
    entries.extend([
        work(
            "restore",
            "75 original approval ordinals vs prepared WTN individual and 72 grouped reads",
        ),
        json!([
            "work",
            ["pairs", "restore", "grouped.holdout", 0],
            "31 pairs per control and part"
        ]),
        json!([
            "work",
            ["decide", "ledger"],
            "ledger_decision routes measured reads and pre-submission writes only"
        ]),
        json!([
            "work",
            ["decide", "history_join"],
            "table verdict train holdout stamps [decide,ledger,stamp]"
        ]),
        json!([
            "work",
            ["decide", "event_program", "holdout"],
            "table part veto extrema pair links 131 requires no loss vs 128"
        ]),
        json!([
            "native",
            [13, 112],
            "history_join 146 WTN prefixes vs saved 129 recovery stream",
            "temporary_only"
        ]),
        work(
            "history_join|[history_join,117_key]",
            "one grouped approval-bound read no retry or ack",
        ),
        json!([
            "native",
            [13, 111],
            "one host process guarded recovery and snapshot 145",
            "temporary_only"
        ]),
        work(
            "event_session",
            "paired WTN add + snapshot vs 145 elapsed ns peak RSS",
        ),
        json!([
            "work",
            ["decide", "event_session"],
            "145 vs both baselines train holdout ratio spread hold reason no dispatch"
        ]),
        json!([
            "work",
            ["decide", "session_split", "holdout"],
            "event_session or session_split min max pair witnesses"
        ]),
        work(
            "session_split",
            "paired 144 + 142 vs 145 with identical transcript",
        ),
        json!([
            "native",
            [13, 110],
            "event_stage stage_compile one preparation then 120 and 142 vs WTN add + snapshot",
            "temporary_only"
        ]),
        work("event_stage", "paired 144 + 142 total elapsed ns max RSS"),
        work(
            "stage_compile",
            "compiler 143 143 142 vs 144 same bytes ns and heap",
        ),
        json!([
            "native",
            [13, 109],
            "event_snapshot commit 142 recover 120 vs WTN add and snapshot",
            "temporary_only"
        ]),
        work(
            "event_snapshot",
            "paired sum ns max RSS prepare 143 separate train holdout",
        ),
    ]);
}
