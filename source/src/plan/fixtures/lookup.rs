use super::Probe;
use serde_json::{Value, json};

mod delivery;
mod delta;
mod readers;

fn probe(id: &'static str, op: &'static str, args: Value, want: Value) -> Probe {
    Probe { id, op, args, want }
}

fn digest(v: &Value) -> String {
    crate::hash(&serde_json::to_vec(v).unwrap())
}

fn graph() -> Value {
    json!([
        [[1, 11, 1], [2, 12, 0], [3, 13, 0], [4, 14, 2], [5, 15, 4]],
        [
            [3, "call", 4],
            [2, "alias", 3],
            [3, "call", 1],
            [1, "call", 2]
        ]
    ])
}

fn postings() -> Probe {
    let roots = [
        "feature_index",
        "feature_index.typed_alias",
        "feature_index.typed_alias.extra",
        "feature_delta",
        "feature_delta.delta_resume",
        "delivery_index",
        "reader_isolation",
        "reader_isolation.reader_handoff",
    ];
    let mut names = Vec::new();
    let mut prefixes = vec!["".to_owned(), "Feature".to_owned(), "zzz".to_owned()];
    for root in roots {
        names.push(root.to_owned());
        prefixes.push(root.to_owned());
        prefixes.push(format!("{root}."));
        for i in 0..31 {
            let key = format!("{root}.v{i:02}");
            if i % 2 == 0 {
                prefixes.push(key.clone());
            }
            names.push(key);
        }
    }
    names.sort_unstable();
    let intervals: Vec<_> = prefixes
        .iter()
        .map(|prefix| {
            let first = names.iter().filter(|s| *s < prefix).count();
            let matches = names
                .iter()
                .filter(|s| s.starts_with(prefix.as_str()))
                .count();
            [first, first + matches]
        })
        .collect();
    let keys: Vec<_> = names
        .iter()
        .enumerate()
        .map(|(i, name)| (name, i + 1))
        .collect();
    probe(
        "wtn-zyme#feature_index.prefix_postings",
        "fx_prefix",
        json!([keys, prefixes]),
        json!(intervals),
    )
}

fn slice() -> Probe {
    let nodes: Vec<_> = (10000..10256).map(|i| [i, i + 1000, 1]).collect();
    let links: Vec<_> = (10000..10255).map(|i| (i, "call", i + 1)).collect();
    let known: Vec<_> = links.iter().step_by(11).collect();
    let unseen: Vec<_> = links
        .iter()
        .filter(|e| !known.contains(e))
        .take(164)
        .collect();
    let want = json!({"edges":unseen,"more":true});
    let envelope = json!({"authority":"none","dispatch":false,"preview":want});
    let reserve = 4096 - envelope.to_string().len();
    probe(
        "wtn-zyme#feature_index.context_slice",
        "fx_slice",
        json!([[nodes, links], 10000, known, 4096, reserve]),
        want,
    )
}

pub(super) fn cases() -> Vec<Probe> {
    let defs = json!([
        [1, 11, 41, 0, 8, [2, 20]],
        [2, 12, 42, 17, 21, [3, 5]],
        [3, 13, 43, 5, 90, null]
    ]);
    let recipes = json!([
        [2, [1, 8], [[7, false]]],
        [1, [1, 3], [[7, true], [7, true]]],
        [3, [1], [[7, true]]]
    ]);
    let keys = json!([["a", 1], ["ab", 2], ["ac", 3], ["b", 4]]);
    let cursor = digest(&json!([["features", 7, "a", keys], 2, 2]));
    let modules = json!([
        [1, 10, 1, "mod/x"],
        [2, 10, 2, "mod/x"],
        [3, 11, 3, "lib"],
        [4, 12, 4, "app"],
        [5, 13, 5, "lib"]
    ]);
    let mut probes = vec![
        probe(
            "wtn-zyme#feature_index.symbol_origin",
            "fx_origin",
            json!([defs, [[1, 7], [2, 17]]]),
            json!([
                [[1, 11, 41, 7], [2, 12, 42, 20], [3, 13, 43, 5]],
                [[2, 12, 42, 17], [3, 13, 43, 5]]
            ]),
        ),
        probe(
            "wtn-zyme#feature_index.effect_path",
            "fx_effect",
            json!([graph(), 1]),
            json!([3, [[1, [1]], [2, [1, 2, 3, 4]]]]),
        ),
        probe(
            "wtn-zyme#feature_index.shape_invert",
            "fx_shape",
            json!([recipes, [1, 0], [[0, 0], [0, 7]]]),
            json!([2]),
        ),
        probe(
            "wtn-zyme#feature_index.absence_reason",
            "fx_absence",
            json!([graph(), [6], [7], 1, 1]),
            json!(["denied", 2]),
        ),
        postings(),
        probe(
            "wtn-zyme#feature_index.snapshot_cursor",
            "fx_cursor",
            json!([keys, 7, "a", 2, [2, cursor]]),
            json!({"page":[["ac",3]],"next":null}),
        ),
        slice(),
        probe(
            "wtn-zyme#feature_index.cross_owner",
            "fx_owner",
            json!([
                modules,
                [[10, 2], [11, 3], [12, 4], [13, 6]],
                [[3, 2], [4, 3], [5, 2], [4, 1]],
                ["mod/x", 2]
            ]),
            json!([10, [3, 4]]),
        ),
        probe(
            "wtn-zyme#feature_index.reader_epoch",
            "fx_epoch",
            json!([
                [[1, 71], [2, 72], [3, 73]],
                3,
                [[10, 1, 71], [11, 1, 71], [12, 3, 73]],
                [10]
            ]),
            json!({"retain":[1,3],"drain":[2]}),
        ),
        probe(
            "wtn-zyme#feature_index.typed_alias",
            "fx_alias",
            json!([
                [[3, 2, 1], [1, 1, 1], [2, 1, 2]],
                [["read", 1], ["read", 2], ["read", 3], ["read", 3]],
                ["read", 1, null]
            ]),
            json!({"live":[1,2,3],"matches":[[1,1,1],[2,1,2]]}),
        ),
    ];
    probes.extend(delta::cases());
    probes.extend(delivery::cases());
    probes.extend(readers::cases());
    probes
}
