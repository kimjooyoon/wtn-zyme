use super::{Probe, digest, graph, probe};
use serde_json::{Value, json};

pub(super) fn cases() -> Vec<Probe> {
    let old = graph();
    let mut widened = old.clone();
    widened[1][0][2] = json!(5);
    let replaced = json!([
        [[1, 11, 1], [2, 12, 0], [3, 13, 0], [5, 15, 4], [6, 16, 1]],
        widened[1]
    ]);
    let peers = json!([[1, 11], [2, 12], [3, 13], [4, 14], [5, 15]]);
    let mut drift = peers.clone();
    drift[3][1] = json!(77);
    let resume = digest(&json!([["delta", [4, 5], [7, 8], [3, 8]], 1, 1]));
    vec![
        probe(
            "wtn-zyme#feature_delta.rename_witness",
            "fd_rename",
            json!([
                [[8, 80, "one/sub.run"], [7, 70, "one/run"]],
                [[3, 30, "one/run"], [8, 80, "two/sub.run"]]
            ]),
            json!({"moves":[[8,"one/sub.run","two/sub.run"]],"added":[3],"removed":[7]}),
        ),
        probe(
            "wtn-zyme#feature_delta.schema_diff",
            "fd_schema",
            json!([
                [
                    [1, 8, true, null],
                    [2, 16, false, 7],
                    [3, 16, false, 0],
                    [4, 8, false, null]
                ],
                [
                    [1, 16, false, 0],
                    [2, 8, false, 7],
                    [3, 16, false, 1],
                    [4, 8, true, null],
                    [5, 8, true, null]
                ]
            ]),
            json!(["breaking", [2, 3, 4, 5]]),
        ),
        probe(
            "wtn-zyme#feature_delta.effect_widen",
            "fd_widen",
            json!([widened, old, [1, 4, 5]]),
            json!([[1, [[2, [1, 2, 3, 4]]]]]),
        ),
        probe(
            "wtn-zyme#feature_delta.obligation_cut",
            "fd_cut",
            json!([old, replaced, [1, 4, 5]]),
            json!({"added":[6],"removed":[4],"affected":[1,2,3,4,6],"roots":[1,4]}),
        ),
        probe(
            "wtn-zyme#feature_delta.retired_key",
            "fd_retired",
            json!([[7], [[5, 7], [3, 5], [8, null]], 3]),
            json!(["retired", [3, 5, 7], null]),
        ),
        probe(
            "wtn-zyme#feature_delta.parallel_edits",
            "fd_parallel",
            json!([
                [[[1, 11, 0], [2, 12, 0], [3, 13, 1]], []],
                [[[3, [13, 1], null]], []],
                [[], [[2, "call", 3, true]]]
            ]),
            json!({"commutes":false,"root":null}),
        ),
        probe(
            "wtn-zyme#feature_delta.peer_drift",
            "fd_peers",
            json!([peers, drift, [[1, 2], [1, 3], [2, 4], [3, 4]]]),
            json!({"changed":[4],"affected":[1,2,3,4]}),
        ),
        probe(
            "wtn-zyme#feature_delta.evidence_delta",
            "fd_evidence",
            json!([
                old,
                old,
                [[11, 1, 50, [3]], [12, 4, 51, [1, 2]], [13, 5, 52, []]],
                [[1, 52, [3]], [4, 51, [2, 1]], [5, 52, []]]
            ]),
            json!([13]),
        ),
        probe(
            "wtn-zyme#feature_delta.delta_resume",
            "fd_resume",
            json!([[4, 5], [8, 7], [8, 3], 1, [1, resume]]),
            json!({"page":[["add",3]],"next":null}),
        ),
        inverse(),
    ]
}

fn inverse() -> Probe {
    let nodes = [[1, 11, 0], [2, 12, 1], [3, 13, 0], [4, 14, 1]];
    let mut links = vec![(1, "call", 2), (1, "call", 4), (3, "call", 4)];
    let root = digest(&json!([nodes, links]));
    links.reverse();
    let mut edits = Vec::new();
    let mut undo = Vec::new();
    for a in 1..4 {
        for b in a + 1..=4 {
            let add = !links.contains(&(a, "call", b));
            edits.push((a, "call", b, add));
            undo.push((a, "call", b, !add));
        }
    }
    undo.reverse();
    let args: Value = json!([[nodes, links], [[], edits], [[], undo]]);
    probe(
        "wtn-zyme#feature_delta.inverse_update",
        "fd_inverse",
        args,
        json!({"restored":true,"root":root}),
    )
}
