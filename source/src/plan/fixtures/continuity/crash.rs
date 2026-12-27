use super::{Probe, digest, probe};
use serde_json::{Value, json};

pub(super) fn cases() -> Vec<Probe> {
    let frames = json!([[7, 17, 2, "0001"], [7, 18, 3, "ff8866"], [7, 0, 2, "0002"]]);
    let mut out = Vec::new();
    for flushed in 0..=25 {
        let safe = match flushed {
            0..=7 => 0,
            8..=16 => 8,
            17..=24 => 17,
            _ => 25,
        };
        for seen in [flushed, 25]
            .into_iter()
            .take(if flushed == 25 { 1 } else { 2 })
        {
            out.push(probe(
                "wtn-zyme#crash_replay.durable_prefix",
                "crash_prefix",
                json!([[seen, flushed, frames]]),
                json!(["prefix", safe, seen - safe]),
            ));
        }
    }
    out.push(probe(
        "wtn-zyme#crash_replay.gap_quarantine",
        "crash_gap",
        json!([[
            40,
            40,
            [
                [7, 17, 2, "0001"],
                [7, 18, 1, "ff8866"],
                [7, 0, 2, "0002"],
                [2, 8, 1, "ab"],
                [2, 0, 2, "0001"]
            ]
        ]]),
        json!(["quarantine", 8, "length"]),
    ));
    let complete = json!([25, 25, frames]);
    let torn = json!([25, 24, frames]);
    let later = json!([26, 25, [frames[0], frames[1], frames[2], [8, 50, 1, "00"]]]);
    for (stream, want) in [
        (&torn, json!(["hold", null, false])),
        (&complete, json!(["recorded", "ff8866", false])),
        (&later, json!(["recorded", "ff8866", false])),
    ] {
        out.push(probe(
            "wtn-zyme#crash_replay.missing_reply_resolution",
            "crash_reply",
            json!([stream, [7, 18]]),
            want,
        ));
    }
    let tasks = json!([
        [17, "effect", []],
        [18, "effect", []],
        [19, "effect", []],
        [3, "pure", []],
        [4, "read", [17, 3]],
        [5, "pure", [18, 19]],
        [6, "pure", [4, 5]]
    ]);
    for (stream, want) in [
        (
            &complete,
            json!(["frontier", [3, 17, 18], [4], [[5, [19]], [6, [4, 5]]], [19]]),
        ),
        (&torn, json!(["hold", "missing_commit", 17])),
    ] {
        out.push(probe(
            "wtn-zyme#crash_replay.action_resume_frontier",
            "crash_frontier",
            json!([stream, [17, 3], tasks]),
            want,
        ));
    }
    let h = "3".repeat(64);
    let start = digest(json!(["zyme.crash.root", 1, h]));
    let committed = digest(json!([start, 7, 25, [[17, [0, 1]], [18, [255, 136, 102]]]]));
    for (stream, view) in [
        (&torn, json!(["", [], [17, 18], [h, 0, start]])),
        (
            &complete,
            json!(["0001ff8866", [[17, 2], [18, 5]], [], [h, 25, committed]]),
        ),
    ] {
        out.push(probe(
            "wtn-zyme#crash_replay.group_recovery",
            "crash_group",
            json!([stream, h]),
            view,
        ));
    }
    let suffix = json!([
        [8, 41, 2, "7f02"],
        [8, 0, 2, "0001"],
        [8, 41, 2, "7f02"],
        [8, 0, 2, "0001"],
        [3, 7, 1, "aa"],
        [3, 9, 2, "0003"],
        [3, 12, 1, "cc"],
        [3, 0, 2, "0003"],
        [5, 18, 1, "dd"],
        [5, 0, 2, "0001"]
    ]);
    let log = json!([77, 77, suffix]);
    let first = digest(json!([start, 8, 16, [[41, [127, 2]]]]));
    let second = digest(json!([
        first,
        3,
        62,
        [[7, [170]], [9, [0, 3]], [12, [204]]]
    ]));
    let last = digest(json!([second, 5, 77, [[18, [221]]]]));
    let anchor = json!([h, 16, first]);
    let selected = json!([h, 62, second]);
    out.push(probe(
        "wtn-zyme#crash_replay.checkpoint_selection",
        "crash_checkpoint",
        json!([
            log,
            h,
            [
                [selected, true],
                [anchor, true],
                [[h, 77, last], false],
                [["c".repeat(64), 77, last], true],
                [[h, 77, first], true]
            ]
        ]),
        selected,
    ));
    out.push(probe(
        "wtn-zyme#crash_replay.suffix_deduplication",
        "crash_suffix",
        json!([log, h, anchor]),
        json!([3, 5]),
    ));
    let pin = digest(json!(["zyme.crash.log", 1, suffix]));
    let seal = |n, staged| digest(json!(["zyme.crash.cursor", 1, pin, anchor, n, staged]));
    let staged = seal(1, 2);
    let cursor = json!([1, 2, staged]);
    let paused = json!(["more", "7f02", cursor, staged]);
    let serial = "7f02aa0003ccdd";
    let done = json!(["done", serial, null, seal(3, 0)]);
    for (from, view) in [(Value::Null, &paused), (cursor, &done)] {
        out.push(probe(
            "wtn-zyme#crash_replay.bounded_rebuild",
            "crash_rebuild",
            json!([log, h, anchor, from, 2]),
            view.clone(),
        ));
    }
    let corrupted = format!("{}ee{}", "f0".repeat(857), "f0".repeat(166));
    out.push(probe(
        "wtn-zyme#crash_replay.recovery_difference",
        "crash_diff",
        json!([
            "f0".repeat(1024),
            corrupted,
            [[21, 509], [3, 1000], [42, 1024]]
        ]),
        json!([[3, 857, 858]]),
    ));
    for (view, reopen, want) in [
        (&paused, serial, json!(["hold", "incomplete"])),
        (&done, serial, json!(["stable", serial])),
        (&done, "7f02aa0003ccde", json!(["quarantine", "second"])),
    ] {
        out.push(probe(
            "wtn-zyme#crash_replay.reopen_decision",
            "crash_open",
            json!([log, h, anchor, view, serial, serial, reopen]),
            want,
        ));
    }
    out
}
