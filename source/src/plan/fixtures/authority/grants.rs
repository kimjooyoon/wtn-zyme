use super::{Probe, READERS, Task, json};

const SCOPE: Task = Task(
    "wtn-zyme#grant_snapshot.host_identity_binding",
    "reader_scope",
);
const PARTIES: Task = Task("wtn-zyme#grant_snapshot.party_read_batch", "reader_parties");
const INPUTS: Task = Task("wtn-zyme#grant_snapshot.named_input_path", "reader_inputs");
const RECHECK: Task = Task(
    "wtn-zyme#grant_snapshot.live_grant_query_plan",
    "reader_recheck",
);
const DELTA: Task = Task(
    "wtn-zyme#grant_snapshot.dual_revision_intersection",
    "reader_delta",
);
const SEAL: Task = Task(
    "wtn-zyme#grant_snapshot.revocation_reply_barrier",
    "reader_seal",
);
const RESET: Task = Task(
    "wtn-zyme#grant_snapshot.actor_change_invalidation",
    "reader_reset",
);
const SLOTS: Task = Task(
    "wtn-zyme#grant_snapshot.order_alias_isolation",
    "reader_slots",
);
const REVIEW: Task = Task(
    "wtn-zyme#grant_snapshot.dispute_evidence_bundle",
    "reader_review",
);
const EFFECTS: Task = Task(
    "wtn-zyme#grant_snapshot.read_effect_ceiling",
    "reader_effects",
);

fn identities(cases: &mut Vec<Probe>) {
    let deliveries: Vec<_> = (0..16)
        .map(|i| [i + 1, 1, 1, 2, 100 + 4096 * i, 0])
        .collect();
    let all: Vec<_> = (1..=16).collect();
    for (actor, visible) in READERS {
        let at = [1, 2, actor, 4];
        let expected = [visible; 16];
        SEAL.add(
            cases,
            json!([at, deliveries, [], at, [], at, all]),
            json!([true, expected]),
        );
    }
    let orders = [
        [12, 6, 2, 4, 99, 0],
        [11, 6, 1, 2, 99, 1],
        [10, 6, 3, 2, 99, 1],
        [11, 6, 1, 2, 99, 1],
    ];
    for (actor, split, review) in [
        (0, json!([[], [], [10, 11, 12]]), [None, None, None, None]),
        (
            1,
            json!([[11], [10, 12], []]),
            [None, Some(1), None, Some(1)],
        ),
        (
            2,
            json!([[10, 11, 12], [], []]),
            [None, Some(0), Some(0), Some(0)],
        ),
        (3, json!([[10], [11, 12], []]), [None, None, Some(2), None]),
        (5, json!([[], [10, 11, 12], []]), [None, None, None, None]),
    ] {
        let at = [41, 71, actor, 5];
        SCOPE.add(cases, json!([at]), json!((actor != 0).then_some(actor)));
        PARTIES.add(cases, json!([at, orders]), split);
        let args = json!([at, orders, [], at, [], at, [11, 10, 12]]);
        REVIEW.add(
            cases,
            args,
            json!([
                [12, review[0]],
                [11, review[1]],
                [10, review[2]],
                [11, review[3]]
            ]),
        );
    }
    for (next, reset) in [
        ([41, 71, 2, 6], false),
        ([41, 71, 0, 6], true),
        ([41, 71, 1, 6], true),
        ([41, 72, 2, 6], true),
        ([42, 71, 2, 6], true),
    ] {
        RESET.add(cases, json!([[41, 71, 2, 5], next]), json!(reset));
    }
}

fn paths(cases: &mut Vec<Probe>) {
    let pin = [41, 71, 3, 5];
    let orders = [
        [10, 6, 3, 2, 99, 1],
        [11, 6, 1, 2, 99, 1],
        [11, 6, 1, 2, 99, 1],
        [12, 6, 1, 2, 99, 0],
    ];
    let good = [11, 80, 6, 1, 3, 11];
    let args = json!([pin, orders, [good]]);
    INPUTS.add(
        cases,
        args.clone(),
        json!([[10, "party"], [11, ["named", 80]], [12, "missing"]]),
    );
    RECHECK.add(cases, args, json!([5, [11]]));
    for (edge, why) in [
        ([11, 80, 7, 1, 3, 11], "need"),
        ([11, 80, 6, 4, 3, 11], "payer"),
        ([11, 80, 6, 1, 2, 11], "maker"),
        ([11, 80, 6, 1, 3, 12], "source"),
        ([11, 11, 6, 1, 3, 11], "source"),
    ] {
        let args = json!([pin, orders, [edge, [12, 90, 6, 1, 3, 12]]]);
        INPUTS.add(
            cases,
            args.clone(),
            json!([[10, "party"], [11, why], [12, ["named", 90]]]),
        );
        RECHECK.add(cases, args, json!([5, [12]]));
    }
    let head = [41, 71, 3, 6];
    let live = [[11, 81, 6, 1, 3, 11], [12, 82, 6, 1, 3, 12]];
    let page = json!([pin, orders, [good], head, live, head, [10, 11, 12]]);
    SLOTS.add(cases, page.clone(), json!([0, 0, 0, null]));
    let mut partial = page.clone();
    partial[6] = json!([11]);
    SLOTS.add(cases, partial, json!([null, 1, 1, null]));
    let mut stale = page;
    stale[5] = json!([41, 71, 3, 7]);
    SEAL.add(
        cases,
        stale.clone(),
        json!([false, [false, false, false, false]]),
    );
    SLOTS.add(cases, stale, json!([null, null, null, null]));
}

fn intersection(cases: &mut Vec<Probe>) {
    let pin = [41, 71, 3, 5];
    let head = [41, 71, 3, 6];
    let orders = [[11, 6, 1, 2, 99, 1]];
    let grant = json!([[11, 80, 6, 1, 3, 11]]);
    for (before, after, state) in [
        (json!([]), json!([]), "neither"),
        (grant.clone(), json!([]), "revoked"),
        (json!([]), grant.clone(), "future"),
        (grant.clone(), grant.clone(), "both"),
    ] {
        DELTA.add(
            cases,
            json!([pin, orders, before, head, after]),
            json!([[11, state]]),
        );
        let visible = state == "both";
        SEAL.add(
            cases,
            json!([pin, orders, before, head, after, head, [11]]),
            json!([true, [visible]]),
        );
        EFFECTS.add(
            cases,
            json!([pin, orders, before, head, after, head, [11], 15]),
            if visible {
                json!([[11, 1, 14]])
            } else {
                json!([[11, 0, 15]])
            },
        );
    }
    EFFECTS.add(
        cases,
        json!([pin, orders, grant, head, grant, head, [11], 14]),
        json!([[11, 0, 14]]),
    );
    for at in [[41, 71, 3, 4], [41, 71, 0, 6], [41, 72, 3, 6]] {
        DELTA.add(
            cases,
            json!([pin, orders, grant, at, grant]),
            json!([[11, "changed"]]),
        );
        SEAL.add(
            cases,
            json!([pin, orders, grant, at, grant, at, [11]]),
            json!([false, [false]]),
        );
    }
}

pub(super) fn add(cases: &mut Vec<Probe>) {
    identities(cases);
    paths(cases);
    intersection(cases);
}
