use super::{Probe, digest, probe};
use serde_json::{Value, json};

const OWNER: [u64; 4] = [5, 1, 1, 3];

fn handles(root: &Value) -> impl Fn([u64; 4]) -> Value + '_ {
    let mut rows = root[2].as_array().unwrap().clone();
    rows.sort_unstable_by_key(|r| r[0].as_u64().unwrap());
    let image = digest(&json!(["root/1", root[0], root[1], rows]));
    move |owner| json!([root[1], digest(&json!(["reader/1", image, owner]))])
}

fn cursor(pin: &Value, pos: usize) -> Value {
    json!([pos, digest(&json!(["scan/1", pin, pos]))])
}

fn share(root: &Value) -> Probe {
    let hosts: Vec<_> = (1..=256).map(|i| [5, i, i, 3]).collect();
    let pins: Vec<_> = hosts.iter().copied().map(handles(root)).collect();
    probe(
        "wtn-zyme#reader_isolation.shared_snapshot",
        "epoch_share",
        json!([root, hosts]),
        json!([7, pins]),
    )
}

fn handoff(old: &Value, new: &Value) -> Probe {
    let handle = handles(old);
    let mut outgoing = Vec::new();
    let mut incoming = Vec::new();
    let mut replacements = Vec::new();
    for i in 1..=256 {
        let prior = [5, i, i, 3];
        let next = [5, i + 256, i + 256, 4];
        let saved = handle(prior);
        let replacement = handle(next);
        let paused = |pin: &Value| match i {
            1 => cursor(pin, 1),
            256 => cursor(pin, 2),
            _ => Value::Null,
        };
        outgoing.push(json!([prior, saved, paused(&saved)]));
        incoming.push(next);
        replacements.push(json!([replacement, paused(&replacement)]));
    }
    probe(
        "wtn-zyme#reader_isolation.reader_handoff",
        "epoch_handoff",
        json!([[old, new], outgoing, incoming]),
        json!({"replacements":replacements,"release_revisions":[]}),
    )
}

fn summary() -> Probe {
    let root = json!([
        5,
        9,
        [
            [40, 1, 1, 1000000000],
            [10, 2, 1, 1000000000],
            [50, 2, 1, 1000000000],
            [20, 1, 1, 1000000000],
            [60, 2, 1, 1000000000],
            [30, 3, 1, 5],
            [70, 1, 2, 7]
        ]
    ]);
    let pin = handles(&root)(OWNER);
    probe(
        "wtn-zyme#reader_isolation.partitioned_summary",
        "epoch_summary",
        json!([root, OWNER, pin, [2, 1], [2, 9, 1]]),
        json!([9, [[2, 1, 7], [9, 0, 0], [1, 5, 5_000_000_000_u64]]]),
    )
}

pub(super) fn cases() -> Vec<Probe> {
    let old = json!([5, 7, [[30, 2, 1, 9], [10, 1, 1, 3], [20, 1, 2, 1]]]);
    let new = json!([
        5,
        8,
        [[5, 2, 2, 12], [10, 2, 2, 4], [30, 2, 1, 9], [40, 1, 1, 2]]
    ]);
    let old_handle = handles(&old);
    let saved = old_handle(OWNER);
    let fresh = handles(&new)(OWNER);
    let at = cursor(&saved, 1);
    let bytes = json!([[10, 1, 1, 3], [20, 1, 2, 1]]).to_string().len();
    let recycled = [5, 9, 1, 4];
    vec![
        share(&old),
        probe(
            "wtn-zyme#reader_isolation.snapshot_multi_get",
            "epoch_get",
            json!([old, OWNER, saved, [20, 77, 10, 20, 77]]),
            json!([
                7,
                [[20, 1, 2, 1], null, [10, 1, 1, 3], [20, 1, 2, 1], null],
                [77, 77]
            ]),
        ),
        probe(
            "wtn-zyme#reader_isolation.page_continuation",
            "epoch_page",
            json!([old, OWNER, saved, at, 2]),
            json!([7, [[20, 1, 2, 1], [30, 2, 1, 9]], null]),
        ),
        probe(
            "wtn-zyme#reader_isolation.range_preview",
            "epoch_range",
            json!([old, OWNER, saved, [10, 30], bytes - 1]),
            json!([7, 2, 10, bytes, false]),
        ),
        probe(
            "wtn-zyme#reader_isolation.indexed_projection",
            "epoch_project",
            json!([new, OWNER, fresh, [1, null], ["value", "part"]]),
            json!([8, [[30, [9, 2]], [40, [2, 1]]]]),
        ),
        probe(
            "wtn-zyme#reader_isolation.read_after_ack",
            "epoch_ack",
            json!([OWNER, [5, 8], [old]]),
            json!(["wait", 8]),
        ),
        probe(
            "wtn-zyme#reader_isolation.snapshot_delta",
            "epoch_delta",
            json!([OWNER, [old, saved], [new, fresh], [40, 30, 20, 10, 99]]),
            json!({"from":7,"to":8,"added":[[40,1,1,2]],"changed":[[10,2,2,4]],"removed":[20]}),
        ),
        probe(
            "wtn-zyme#reader_isolation.expired_cursor_recovery",
            "epoch_recover",
            json!([old, recycled, saved, at]),
            json!(["restart", old_handle(recycled), null]),
        ),
        summary(),
        handoff(&old, &new),
    ]
}
