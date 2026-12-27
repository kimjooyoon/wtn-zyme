use super::{BTreeMap, Graph, Value, catalog, json};
use crate::plan::screen;

pub(super) fn rows(g: &Graph, args: &[Value]) -> Option<Vec<Value>> {
    let filter = match args {
        [] => None,
        [family] => Some(family.as_str()?),
        _ => return None,
    };
    let c = catalog();
    let group = g.pending_batch();
    let mut out = Vec::new();
    let mut families = BTreeMap::new();
    let cols = screen::columns(g);
    let mut labels = vec!["implementation", "test", "measurement", "held"];
    if cols.values().any(|r| screen::skipped(r)) {
        labels.push("fixed_hold");
    }
    let mut totals = vec![0usize; labels.len()];
    for i in group.ranks {
        let id = &c.order[i];
        let family = c.items[id].family;
        if filter.is_some_and(|f| f != family) {
            continue;
        }
        let trial = g.trials.get(id);
        let reason = if !g.inventory.live.contains_key(id) {
            0
        } else if g.tests_for(id).next().is_none() {
            1
        } else if trial.is_none() && cols.get(id.as_str()).is_some_and(|r| screen::skipped(r)) {
            4
        } else if trial.is_none() {
            2
        } else {
            3
        };
        totals[reason] += 1;
        if filter.is_some() {
            let (why, next) = match (reason, trial) {
                (3, Some(t)) => (
                    t["hold"].clone(),
                    if screen::held(t, id).is_some() {
                        json!(["work", ["screen", id]])
                    } else if t["hold"] == "inconclusive" && t["profile"].get("spread").is_some() {
                        json!(["work", ["spread", id]])
                    } else {
                        json!(["worth", id])
                    },
                ),
                (4, _) => (
                    cols[id.as_str()][8][1].clone(),
                    json!(["work", ["screen", id]]),
                ),
                (2, _) if cols.contains_key(id.as_str()) => {
                    (json!("compiler_only"), json!(["work", ["columns", id]]))
                }
                (2, _) => (Value::Null, json!(["worth", id])),
                _ => (Value::Null, json!(["work", id])),
            };
            out.push(json!([i + 1, id, labels[reason], why, next]));
        } else {
            let (_, counts) = families
                .entry(family)
                .or_insert_with(|| (i + 1, vec![0usize; labels.len()]));
            counts[reason] += 1;
        }
    }
    if filter.is_some() {
        return (!out.is_empty()).then_some(out);
    }
    let mut order: Vec<_> = families.into_iter().collect();
    order.sort_by_key(|(_, v)| v.0);
    out.push(json!([
        "pending",
        group.summary["size"],
        "minimum",
        group.summary["minimum"],
        "verified",
        g.inventory.verified.len(),
        "ledger_attached",
        g.ledger.is_some(),
        "dispatch",
        false
    ]));
    out.push(json!([labels, totals]));
    out.extend(
        order
            .into_iter()
            .map(|(key, (rank, counts))| json!([rank, key, counts, ["work", ["gaps", key]]])),
    );
    Some(out)
}

#[test]
fn pending_families_do_not_confuse_absence_with_a_held_comparison() {
    let mut g = Graph::default();
    let ids = &catalog().order;
    let family = catalog().items[&ids[0]].family;
    for (i, id) in ids.iter().take(4).enumerate() {
        if i < 3 {
            g.inventory.live.insert(id.clone(), "wire".into());
        }
        if i > 0 {
            let name = "wtn-zyme/tests/recovery.rs";
            g.data.files.insert(name.to_owned());
            g.data.link(id, "checked_by", name);
        }
    }
    g.trials.insert(
        ids[1].clone(),
        json!({"hold":"inconclusive","profile":{"spread":[]}}),
    );
    let split = rows(&g, &[json!(family)]).unwrap();
    assert_eq!(split[0][2], "test");
    assert_eq!(split[1][2], "held");
    assert_eq!(split[1][4], json!(["work", ["spread", ids[1]]]));
    assert_eq!(split[2][2], "measurement");
    assert_eq!(split[3][2], "implementation");
    let first = g.work_rows(&json!("gaps")).unwrap();
    assert_eq!(first[2][2], json!([split.len() - 3, 1, 1, 1]));
    g.inventory.verified.insert(ids[1].clone());
    let left = rows(&g, &[json!(family)]).unwrap();
    assert_eq!(left.len() + 1, split.len());
    assert!(left.iter().all(|r| r[1] != ids[1]));
    assert!(g.work_rows(&json!(["gaps", "unknown"])).is_none());
    assert!(g.work_rows(&json!(["gaps", family, 0])).is_none());
}
