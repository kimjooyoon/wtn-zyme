use crate::plan::catalog;
use crate::{BTreeMap, BTreeSet, Graph, Value, json};

const DIR: &str = "wtn-zyme/source/src/plan/fixtures/renewal";

fn siblings() -> Graph {
    let mut g = Graph {
        epoch: "b".repeat(64),
        ..Graph::default()
    };
    let pins: Value = serde_json::from_str(include_str!("../../../../ci/source.json")).unwrap();
    g.repos.insert("wtn-zyme".into(), "a".repeat(40));
    for pin in pins.as_array().unwrap() {
        g.repos.insert(
            pin[0].as_str().unwrap().into(),
            pin[2].as_str().unwrap().into(),
        );
    }
    let c = catalog();
    let pending = g.pending_batch().ranks;
    assert_eq!(pending, (0_usize..110).collect::<Vec<_>>());
    let mut families = BTreeSet::new();
    for (i, ranks) in pending.as_chunks::<10>().0.iter().enumerate() {
        let family = c.items[&c.order[ranks[0]]].family;
        assert!(families.insert(family));
        let path = format!("{DIR}/leaf_{i}.rs");
        assert!(g.data.files.insert(path.clone()));
        for &rank in ranks {
            let id = &c.order[rank];
            assert_eq!(c.items[id].family, family);
            g.data.link(id, "fixture", &path);
        }
    }
    assert_eq!(families.len(), 11);
    g
}

fn refill(g: &Graph) -> Vec<Value> {
    g.work_rows(&json!(["refill", g.epoch, 6, [], []])).unwrap()
}

#[test]
fn explicit_scope_binds_current_ticket_and_disallows_other_lanes_and_shared_parents() {
    let mut g = siblings();
    for file in &g.data.files {
        g.files.insert(
            file.clone(),
            crate::git::File {
                id: "1".repeat(40),
                text: String::new(),
                bytes: 0,
                lines: 0,
            },
        );
    }
    let schedule = g.work_rows(&json!(6)).unwrap();
    let mut paths = BTreeSet::new();
    for lane in &schedule[1..] {
        let stamp = &lane[3][1];
        let scope = g.work_rows(&json!(["scope", stamp])).unwrap();
        assert_eq!(scope[0]["exclusive"], false);
        for entry in &scope[1..] {
            let path = &entry[0];
            assert!(paths.insert(path.as_str().unwrap().to_owned()));
            let ok = g.work_rows(&json!(["scope", stamp, [path]])).unwrap();
            assert_eq!(ok[0][0], "within");
            let other = &schedule[(lane[0].as_u64().unwrap() as usize + 1) % 6 + 1][3][1];
            for (ticket, change) in [(other, path), (stamp, &json!(format!("{DIR}.rs")))] {
                let denied = g.work_rows(&json!(["scope", ticket, [change]])).unwrap();
                assert_eq!(denied[0][1], "outside_scope");
            }
        }
    }
    assert_eq!(paths.len(), 11);
    g.epoch = "e".repeat(64);
    assert_eq!(
        g.work_rows(&json!(["scope", schedule[1][3][1]])).unwrap()[0][0],
        "hold"
    );
}

#[test]
fn sibling_paths_fill_all_six_lanes_without_splitting_a_family() {
    let g = siblings();
    let plan = g.work_rows(&json!(6)).unwrap();
    assert_eq!(plan.len(), 7);
    let mut owners = BTreeMap::new();
    let mut ranks = BTreeSet::new();
    for (lane, row) in plan[1..].iter().enumerate() {
        assert_eq!(row[0], lane);
        assert_eq!(row[3][0], "work");
        let items = g.work_rows(&row[3][1]).unwrap();
        assert!(!items.is_empty());
        assert_eq!(row[1], items.len());
        for item in items {
            let rank = item[0].as_u64().unwrap();
            assert!(ranks.insert(rank));
            let family = (rank - 1) / 10;
            assert_eq!(*owners.entry(family).or_insert(lane), lane);
        }
    }
    assert_eq!(ranks, (1_u64..=110).collect::<BTreeSet<_>>());
    assert_eq!(owners.len(), 11);
}

#[test]
fn five_single_acknowledgements_assign_every_remaining_group_once() {
    let g = siblings();
    let mut rows = refill(&g);
    let mut active = [1_usize, 11, 21, 31, 41, 51];
    let mut assigned = BTreeSet::new();
    let mut closed = BTreeSet::new();
    assert_eq!(rows.len(), 7);
    assert_eq!(rows[0]["unclaimed"], 5);
    for (lane, &id) in active.iter().enumerate() {
        assert_eq!(rows[1 + lane], json!([lane, "next", id]));
        assert!(assigned.insert(id));
    }
    for (step, lane) in [2_usize, 4, 2, 0, 5].into_iter().enumerate() {
        let id = active[lane];
        assert!(closed.insert(id));
        let request = json!(["resume", rows[0]["resume"], [[lane, id]]]);
        rows = g.work_rows(&request).unwrap();
        assert_eq!(rows.len(), 7);
        assert_eq!(rows[0]["unclaimed"], 4 - step);
        assert_eq!(rows[0]["resume"][2], json!(closed));
        assert_eq!(rows[0]["dispatch"], false);
        assert_eq!(rows[0]["promote"], false);
        active[lane] = 61 + 10 * step;
        assert!(assigned.insert(active[lane]));
        for (other, &group) in active.iter().enumerate() {
            let status = if other == lane { "next" } else { "active" };
            assert_eq!(rows[1 + other], json!([other, status, group]));
            assert_eq!(rows[0]["resume"][3][other], json!([other, group]));
            assert!(!closed.contains(&group));
        }
    }
    assert_eq!(
        assigned,
        (1_usize..=101).step_by(10).collect::<BTreeSet<_>>()
    );
    assert!(g.inventory.verified.is_empty());
}

#[test]
fn merging_two_unassigned_groups_invalidates_the_same_epoch_stamp() {
    let mut g = siblings();
    let before = refill(&g);
    let state = &before[0]["resume"];
    let old = json!(["resume", state, [[2, 21]]]);
    assert_eq!(g.work_rows(&old).unwrap()[3], json!([2, "next", 61]));

    let shared = format!("{DIR}/shared.rs");
    g.data.files.insert(shared.clone());
    for rank in [98_usize, 106] {
        g.data.link(&catalog().order[rank], "fixture", &shared);
    }

    let after = refill(&g);
    let fresh = &after[0]["resume"];
    assert_eq!(before[0]["snapshot"], after[0]["snapshot"]);
    assert_eq!(before[0]["unclaimed"], 5);
    assert_eq!(after[0]["unclaimed"], 4);
    assert_eq!(&before[1..], &after[1..]);
    assert_eq!(
        &state.as_array().unwrap()[..4],
        &fresh.as_array().unwrap()[..4]
    );
    assert_ne!(state[4], fresh[4]);
    if let Some(hold) = g.work_rows(&old) {
        assert_eq!(hold.len(), 1);
        assert_eq!(hold[0]["hold"], "stale");
        assert!(hold[0].get("resume").is_none());
    }
    let resumed = g.work_rows(&json!(["resume", fresh, [[2, 21]]])).unwrap();
    assert_eq!(resumed[3], json!([2, "next", 61]));
    assert_eq!(resumed[0]["unclaimed"], 3);
}
