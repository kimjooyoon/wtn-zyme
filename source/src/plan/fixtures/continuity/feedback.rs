use super::{Probe, digest, probe};
use serde_json::json;

fn pin(c: &str) -> String {
    c.repeat(64)
}

pub(super) fn cases() -> Vec<Probe> {
    let graph = json!([
        "recover",
        5,
        [
            ["read", []],
            ["pure", []],
            ["effect", [0]],
            ["read", [2]],
            ["pure", [3, 0]],
            ["pure", [4, 0, 3]]
        ]
    ]);
    let trace = [
        (0, "verified"),
        (2, "issued"),
        (2, "committed"),
        (2, "verified"),
        (3, "verified"),
        (4, "verified"),
        (5, "verified"),
    ];
    let mut out = Vec::new();
    let cuts = [
        ("next", 0),
        ("hold", 2),
        ("hold", 2),
        ("verify", 2),
        ("next", 3),
        ("next", 4),
        ("next", 5),
        ("done", 5),
    ];
    for (end, cut) in cuts.iter().enumerate() {
        out.push(probe(
            "wtn-zyme#feedback_resume.checkpoint_cut",
            "resume_cut",
            json!([graph, &trace[..end]]),
            json!(cut),
        ));
    }
    let [a, b, c, d, e] = ["a", "b", "c", "d", "e"].map(pin);
    let bindings = json!([["right", b], ["left", a]]);
    let links = json!({"left":a,"right":b});
    let subject = pin("5");
    let intent = digest(json!(["zyme.resume", 1, graph, subject, links]));
    let base = json!([graph, subject, bindings]);
    for (token, inputs) in [
        (&subject, bindings.clone()),
        (&subject, json!([["left", a], ["right", b]])),
        (&e, bindings),
    ] {
        out.push(probe(
            "wtn-zyme#feedback_resume.intent_fingerprint",
            "resume_intent",
            json!([graph, token, inputs]),
            json!(digest(json!(["zyme.resume", 1, graph, token, links]))),
        ));
    }
    let saved = json!([intent, a, b, c, 50]);
    let now = json!([intent, a, b, c, 49]);
    out.push(probe(
        "wtn-zyme#feedback_resume.evidence_refresh",
        "resume_fresh",
        json!([saved, [intent, a, d, c, 49]]),
        json!("policy"),
    ));
    let prior = json!([["read", 1], ["read", 2], ["read", 3], ["write", 4]]);
    let current = json!([["read", 2], ["read", 1], ["read", 4], ["write", 3]]);
    out.push(probe(
        "wtn-zyme#feedback_resume.reopen_scope",
        "resume_reads",
        json!([saved, now, prior, current]),
        json!(["valid", [1, 2]]),
    ));
    let want = json!(["next", 5, [4, 0, 3]]);
    let envelope = json!({"authority":"none","dispatch":false,"preview":want});
    let exact = serde_json::to_vec(&envelope).unwrap().len();
    for cap in [4096, 1024, 128, exact] {
        out.push(probe(
            "wtn-zyme#feedback_resume.missing_only",
            "resume_need",
            json!([graph, &trace[..6], cap]),
            want.clone(),
        ));
    }
    for (end, state, node) in [(2, "hold", 2), (3, "verify", 2), (7, "done", 5)] {
        out.push(probe(
            "wtn-zyme#feedback_resume.missing_only",
            "resume_need",
            json!([graph, &trace[..end], 128]),
            json!([state, node, []]),
        ));
    }
    let parents: Vec<_> = (0..96).rev().collect();
    let mut nodes = vec![json!(["read", []]); 96];
    nodes.push(json!(["pure", parents]));
    let verified: Vec<_> = (0..96).map(|i| (i, "verified")).collect();
    out.push(probe(
        "wtn-zyme#feedback_resume.missing_only",
        "resume_need",
        json!([["join", 96, nodes], verified, 512]),
        json!(["next", 96, parents]),
    ));
    for (denied, expected) in [
        (json!([[a, "failed"], [a, "failed"]]), json!(["next", b])),
        (
            json!([[a, "failed"], [a, "failed"], [b, "unsupported"]]),
            json!(["stop", null]),
        ),
        (json!([[d, "uncertain"], [d, "failed"]]), json!(["hold", d])),
    ] {
        let options = json!([
            intent,
            [
                [a, "read", 3],
                [b, "pure", 0],
                [c, "read", 5],
                [d, "effect", 0]
            ]
        ]);
        out.push(probe(
            "wtn-zyme#feedback_resume.failure_branch",
            "resume_branch",
            json!([options, [intent, denied], [3]]),
            expected,
        ));
    }
    for (worker, epoch, time, expected) in [
        ("new", 8, 19, json!(["fenced", null])),
        ("old", 7, 20, json!(["fenced", null])),
        ("new", 8, 20, json!(["next", 3])),
        ("new", 8, 30, json!(["fenced", null])),
    ] {
        out.push(probe(
            "wtn-zyme#feedback_resume.claim_transfer",
            "resume_transfer",
            json!([
                base,
                [intent, "old", 7, 20],
                [intent, "new", 8, 20, 30],
                [worker, epoch, time],
                [intent, 8, &trace[..4]]
            ]),
            expected,
        ));
    }
    out.push(probe(
        "wtn-zyme#feedback_resume.patch_rebase",
        "resume_rebase",
        json!([
            saved,
            now,
            [[b, []], [a, [0]], [a, [1]], [a, []]],
            [
                [0, a, b, []],
                [1, a, c, [[0, d]]],
                [2, a, d, [[1, a]]],
                [3, a, b, []]
            ]
        ]),
        json!(["valid", [3], [1, 2]]),
    ));
    out.push(probe(
        "wtn-zyme#feedback_resume.handoff_capsule",
        "resume_handoff",
        json!([
            saved,
            now,
            prior,
            current,
            [
                [1, "share", a],
                [2, "secret", b],
                [3, "share", c],
                [4, "share", d],
                [5, "share", e]
            ]
        ]),
        json!(["valid", [[1, a]]]),
    ));
    stop_witnesses(&mut out, &intent);
    out
}

fn stop_witnesses(out: &mut Vec<Probe>, intent: &str) {
    let [a, b, c, d] = ["1", "2", "3", "4"].map(pin);
    out.push(probe(
        "wtn-zyme#feedback_resume.stop_witness",
        "resume_stop",
        json!([
            [intent, [[a, "read", 7], [d, "effect", 0]]],
            [intent, [[d, "uncertain"]]],
            [7]
        ]),
        json!(["hold", d]),
    ));
    let first = json!(["available", a]);
    let second = json!(["available", b]);
    let pure = json!(["available", c]);
    let exhausted = json!(["exhausted", null]);
    for (x, y) in [(7, 9), (9, 7)] {
        let options = json!([
            intent,
            [
                [a, "read", x],
                [b, "read", y],
                [c, "pure", 0],
                [d, "effect", 0]
            ]
        ]);
        let need_x = json!(["need_read", x]);
        let need_y = json!(["need_read", y]);
        let grants = [json!([]), json!([x]), json!([y]), json!([x, y])];
        let table = [
            [&pure, &first, &second, &first],
            [&pure, &pure, &second, &second],
            [&pure, &first, &pure, &first],
            [&pure; 4],
            [&need_x, &first, &second, &first],
            [&need_y, &need_y, &second, &second],
            [&need_x, &first, &need_x, &first],
            [&exhausted; 4],
        ];
        let denials = [
            json!([a, "failed"]),
            json!([b, "unsupported"]),
            json!([c, "failed"]),
        ];
        for (mask, row) in table.iter().enumerate() {
            let denied: Vec<_> = denials
                .iter()
                .enumerate()
                .filter_map(|(bit, entry)| (mask & (1 << bit) != 0).then_some(entry))
                .collect();
            for (scope, want) in grants.iter().zip(row) {
                out.push(probe(
                    "wtn-zyme#feedback_resume.stop_witness",
                    "resume_stop",
                    json!([options, [intent, denied], scope]),
                    json!(want),
                ));
            }
        }
    }
}
