use super::refill::{refill, resume};
use crate::git::File;
use crate::plan::catalog;
use crate::{BTreeSet, Graph, Value, json};

fn paths(group: usize) -> [String; 2] {
    [
        format!("wtn-zyme/source/src/plan/fixtures/handoff/group_{group}.rs"),
        format!("wtn-zyme/tests/handoff/group_{group}.rs"),
    ]
}

fn pinned() -> Graph {
    let mut g = super::pinned_graph();
    let c = catalog();
    for group in [1, 11, 21] {
        let [fixture, test] = paths(group);
        g.data.link(&c.order[group - 1], "fixture", &fixture);
        g.data.link(&c.order[group + 7], "test", &test);
        g.data.link(&c.order[group + 8], "checked_by", &test);
        for (path, lines) in [(fixture, group), (test, group + 1)] {
            g.data.files.insert(path.clone());
            g.files.insert(
                path,
                File {
                    id: format!("{lines:040x}"),
                    text: "\n".repeat(lines),
                    bytes: lines,
                    lines,
                },
            );
        }
    }
    g
}

fn initial(g: &Graph) -> Value {
    let args = [json!(g.epoch), json!(2), json!([]), json!([])];
    let rows = refill(g, &args).unwrap();
    assert_eq!(rows[0]["resume"][3], json!([[0, 1], [1, 11]]));
    rows[0]["resume"].clone()
}

fn active(g: &Graph, state: &Value, second: usize) -> [Vec<Value>; 2] {
    let mut owners = BTreeSet::new();
    [(0, 1), (1, second)].map(|(worker, group)| {
        let pair = [worker, group];
        let [fixture, test] = paths(group);
        let rows = g.work_rows(&json!(["handoff", state, pair])).unwrap();
        assert_eq!(
            rows,
            vec![
                json!({
                    "lane":worker, "group":group, "paths":2, "advisory":true,
                    "dispatch":false, "exclusive":false, "outside":"hold"
                }),
                json!([fixture, format!("{group:040x}"), group]),
                json!([test, format!("{:040x}", group + 1), group + 1]),
            ]
        );
        for row in &rows[1..] {
            assert!(owners.insert(row[0].as_str().unwrap().to_owned()));
        }
        let changed = json!(["handoff", state, pair, [test, fixture]]);
        assert_eq!(
            g.work_rows(&changed).unwrap(),
            vec![json!(["within", pair, 2, "advisory", "no_skip"])]
        );
        rows
    })
}

#[test]
fn refilling_one_worker_preserves_the_other_scope() {
    let g = pinned();
    let first = initial(&g);
    let before = active(&g, &first, 11);
    let rows = resume(&g, &[first, json!([[1, 11]])]).unwrap();
    let state = &rows[0]["resume"];
    assert_eq!(state[2], json!([11]));
    assert_eq!(state[3], json!([[0, 1], [1, 21]]));
    let after = active(&g, state, 21);
    assert_eq!(after[0], before[0]);
    for outside in [&before[1][1][0], &after[0][2][0]] {
        let mixed = json!(["handoff", state, [1, 21], [after[1][1][0], outside]]);
        assert_eq!(
            g.work_rows(&mixed).unwrap(),
            vec![json!(["hold", "outside_scope", outside])]
        );
    }
}

#[test]
fn an_active_group_without_linked_files_holds() {
    let g = pinned();
    let args = [json!(g.epoch), json!(4), json!([]), json!([])];
    let rows = refill(&g, &args).unwrap();
    let state = &rows[0]["resume"];
    assert_eq!(state[3][3], json!([3, 31]));
    assert_eq!(
        g.work_rows(&json!(["handoff", state, [3, 31]])).unwrap(),
        vec![json!(["hold", "missing_paths"])]
    );
}

#[test]
fn missing_file_metadata_holds_the_whole_group_including_valid_deltas() {
    let mut g = pinned();
    let [fixture, test] = paths(21);
    assert!(g.files.remove(&test).is_some());
    let rows = resume(&g, &[initial(&g), json!([[1, 11]])]).unwrap();
    let state = &rows[0]["resume"];
    for query in [
        json!(["handoff", state, [1, 21]]),
        json!(["handoff", state, [1, 21], [fixture]]),
    ] {
        assert_eq!(
            g.work_rows(&query).unwrap(),
            vec![json!(["hold", "missing_paths"])]
        );
    }
}

fn fixture(group: usize) -> String {
    format!("wtn-zyme/source/src/plan/fixtures/siblings/group_{group}.rs")
}

fn test_file(group: usize) -> String {
    format!("wtn-zyme/tests/siblings/group_{group}.rs")
}

fn renewed() -> (Graph, Value) {
    let mut g = super::pinned_graph();
    let order = &catalog().order;
    for ranks in super::groups(&g, &g.pending_batch().ranks) {
        let group = ranks[0] + 1;
        for (rank, edge, path) in [
            (ranks[0], "fixture", fixture(group)),
            (ranks[1], "checked_by", test_file(group)),
        ] {
            g.data.link(&order[rank], edge, &path);
            g.data.files.insert(path.clone());
            g.files.insert(
                path,
                File {
                    id: format!("{rank:040x}"),
                    text: "x\n".into(),
                    bytes: 2,
                    lines: 1,
                },
            );
        }
    }
    let mut rows = refill(&g, &[json!(g.epoch), json!(6), json!([]), json!([])]).unwrap();
    for group in [1, 61] {
        rows = resume(&g, &[rows[0]["resume"].clone(), json!([[0, group]])]).unwrap();
    }
    let state = rows[0]["resume"].clone();
    assert_eq!(state[2], json!([1, 61]));
    assert_eq!(state[3][0], json!([0, 71]));
    assert_eq!(state[3][1], json!([1, 11]));
    (g, state)
}

fn denied(g: &Graph, key: Value) {
    let Some(rows) = g.work_rows(&key) else {
        return;
    };
    let [hold] = rows.as_slice() else {
        panic!("expected a single hold for {key}, got {rows:?}");
    };
    let reason = if hold[0] == "hold" {
        &hold[1]
    } else {
        &hold["hold"]
    };
    assert!(reason.is_string() && reason != "outside_scope", "{hold}");
    let text = hold.to_string();
    assert!(!text.contains("wtn-zyme/"), "{hold}");
    assert!(!g.files.values().any(|f| text.contains(&f.id)), "{hold}");
    assert!(hold.get("paths").is_none() && hold.get("resume").is_none());
}

fn inactive(g: &Graph, state: &Value, pair: &Value) {
    denied(g, json!(["handoff", state, pair]));
    denied(g, json!(["handoff", state, pair, [test_file(11)]]));
}

#[test]
fn malformed_receipts_and_pairs_disclose_no_paths() {
    let (g, state) = renewed();
    let pair = &state[3][0];
    for bad in [
        json!(false),
        json!(null),
        json!({"resume":state}),
        json!([]),
        json!(&state.as_array().unwrap()[..4]),
        json!([g.epoch, 6, [], false, state[4]]),
        json!([g.epoch, 6, state[2], state[3], state[4], null]),
    ] {
        inactive(&g, &bad, pair);
    }
    for bad in [
        json!(false),
        json!([0]),
        json!([0, 71, 0]),
        json!(["0", 71]),
        json!([0, "71"]),
        json!([0.0, 71]),
        json!([0, 71.0]),
        json!([-1, 71]),
        json!([0, 0]),
        json!([6, 71]),
    ] {
        inactive(&g, &state, &bad);
    }
    denied(&g, json!(["handoff", state]));
    denied(&g, json!(["handoff", state, pair, [test_file(71)], false]));
    for bad in [
        json!(null),
        json!(false),
        json!([]),
        json!([test_file(11), 0]),
        json!(vec![fixture(71); 65]),
    ] {
        denied(&g, json!(["handoff", state, pair, bad]));
    }
}

#[test]
fn a_valid_pair_cannot_bypass_receipt_or_group_validation() {
    let (mut g, state) = renewed();
    let pair = &state[3][0];
    let mut seal = state[4].as_str().unwrap().to_owned();
    let replacement = if seal.starts_with('0') { "1" } else { "0" };
    seal.replace_range(..1, replacement);
    for (path, value) in [
        ("/4", json!(seal)),
        ("/4", json!(false)),
        ("/1", json!(7)),
        ("/2/1", json!(81)),
        ("/3/1/1", json!(81)),
        ("/3/1/0", json!(0)),
        ("/3/1/1", json!(71)),
    ] {
        let mut bad = state.clone();
        *bad.pointer_mut(path).unwrap() = value;
        inactive(&g, &bad, pair);
    }
    let rank = catalog().order[91].clone();
    g.inventory.verified.insert(rank.clone());
    inactive(&g, &state, pair);
    g.inventory.verified.remove(&rank);
    g.epoch = "c".repeat(64);
    inactive(&g, &state, pair);
    g.epoch = state[0].as_str().unwrap().into();
    g.repos.remove("wtn-zyme");
    inactive(&g, &state, pair);
}

#[test]
fn finished_unassigned_and_mispaired_groups_cannot_inherit_a_lane() {
    let (g, state) = renewed();
    for pair in [[0, 1], [0, 61], [0, 81], [0, 72], [1, 71], [0, 11]] {
        inactive(&g, &state, &json!(pair));
    }
    let done: Vec<_> = super::groups(&g, &g.pending_batch().ranks)
        .iter()
        .map(|ranks| ranks[0] + 1)
        .collect();
    let parked = refill(&g, &[json!(g.epoch), json!(6), json!(done), json!([])]).unwrap();
    inactive(&g, &parked[0]["resume"], &state[3][0]);
}

#[test]
fn renewed_worker_cannot_touch_past_peer_or_unassigned_files() {
    let (mut g, state) = renewed();
    let pair = &state[3][0];
    for other in [1, 61, 11, 81] {
        for path in [fixture(other), test_file(other)] {
            let changes = json!([fixture(71), path, test_file(71)]);
            let key = json!(["handoff", state, pair, changes]);
            assert_eq!(
                g.work_rows(&key),
                Some(vec![json!(["hold", "outside_scope", path])])
            );
        }
    }
    g.files.remove(&test_file(71)).unwrap();
    inactive(&g, &state, pair);
}
