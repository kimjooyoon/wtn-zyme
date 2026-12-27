use super::{Key, catalog, intent::intents, workflow};
use crate::{BTreeMap, BTreeSet, Graph, Value, json};
use std::sync::OnceLock;

type Index = BTreeMap<Key, BTreeMap<Key, Vec<usize>>>;
const TERMS: &[&str] = &[
    "term",
    "goal",
    "family",
    "outcome",
    "input",
    "output",
    "metric",
    "reference",
    "needs",
    "decision",
    "gain",
    "lower",
];

fn index() -> &'static Index {
    static INDEX: OnceLock<Index> = OnceLock::new();
    INDEX.get_or_init(|| {
        let c = catalog();
        let mut idx = Index::new();
        for (i, id) in c.order.iter().enumerate() {
            let leaf = &c.items[id];
            let rule = &intents()[leaf.family];
            let flow = workflow::workflow(leaf.family);
            let mut add = |field: Key, value: Key| {
                let p = idx.entry(field).or_default().entry(value).or_default();
                if p.last() != Some(&i) {
                    p.push(i)
                }
            };
            for (field, value) in [
                ("goal", rule.goal),
                ("family", leaf.family),
                ("outcome", flow.id),
                ("input", leaf.input),
                ("output", leaf.output),
                ("metric", leaf.check.0),
                ("decision", rule.decision),
                ("gain", rule.gain),
            ] {
                add(field, value)
            }
            for m in flow.gains() {
                add("lower", m)
            }
            for r in rule.reference {
                add("reference", r)
            }
            for need in c.specs[leaf.family]["needs"].as_array().unwrap() {
                add("needs", need.as_str().unwrap())
            }
            if let Some(need) = &leaf.after {
                add("needs", need)
            }
            for name in [
                id.as_str(),
                leaf.input,
                leaf.output,
                rule.decision,
                rule.gain,
                flow.id,
            ] {
                for token in name
                    .split(['_', '.', '#'])
                    .filter(|t| t.len() > 1 && *t != "wtn-zyme")
                {
                    add("term", token)
                }
            }
        }
        idx
    })
}

impl Graph {
    pub fn find_plan(&self, op: &str, key: &Value) -> Option<Vec<Value>> {
        let idx = index();
        let mut rows = vec![];
        if op == "terms" {
            let (field, prefix) = match key {
                Value::String(s) => ("term", s.as_str()),
                Value::Array(a) if a.len() == 2 => (a[0].as_str()?, a[1].as_str()?),
                _ => return None,
            };
            for (word, ids) in idx
                .get(field)?
                .range(prefix..)
                .take_while(|(s, _)| s.starts_with(prefix))
            {
                rows.push(json!([word, ids.len()]));
            }
            return Some(rows);
        }
        let term;
        let query = if let Some(text) = key.as_str() {
            term = json!({"term":text});
            term.as_object()?
        } else {
            key.as_object()?
        };
        if query.is_empty() {
            return None;
        }
        let mut state = None;
        let mut ready = None;
        let mut checkpoint = None;
        let mut bulk = None;
        let mut lists: Vec<&[usize]> = vec![];
        let c = catalog();
        for (field, value) in query {
            match field.as_str() {
                "state" => {
                    let s = value.as_str()?;
                    if !matches!(s, "planned" | "in_progress" | "done") {
                        return None;
                    }
                    state = Some(s)
                }
                "ready" => ready = Some(value.as_bool()?),
                "batch" if value == "active" => bulk = Some(self.pending_batch().ranks),
                "checkpoint" => {
                    checkpoint = Some(if value == "active" {
                        self.active().map_or(0..0, |(_, range)| range)
                    } else {
                        let step = usize::try_from(value.as_u64()?).ok()?;
                        super::status::ranks(step)?
                    });
                }
                f if TERMS.contains(&f) => {
                    let mut append = |v: &Value| -> Option<()> {
                        let word = v.as_str()?;
                        if word.is_empty() {
                            return None;
                        }
                        lists.push(idx[f].get(word).map_or(&[], Vec::as_slice));
                        Some(())
                    };
                    if let Some(words) = value.as_array() {
                        if words.is_empty() || words.len() > 8 {
                            return None;
                        }
                        let mut seen = BTreeSet::new();
                        for w in words {
                            if !seen.insert(w.as_str()?) {
                                return None;
                            }
                            append(w)?
                        }
                    } else {
                        append(value)?
                    }
                }
                _ => return None,
            }
        }
        let positions;
        if let Some(ranks) = &bulk {
            lists.push(ranks);
        }
        if checkpoint.is_some() || lists.is_empty() || ready == Some(true) {
            let range = checkpoint.unwrap_or_else(|| {
                if ready == Some(true) {
                    self.active().map_or(0..0, |(_, range)| range)
                } else {
                    0..c.order.len()
                }
            });
            positions = range.collect::<Vec<_>>();
            lists.push(&positions);
        }
        lists.sort_by_key(|s| s.len());
        for &pos in lists[0] {
            if !lists[1..].iter().all(|s| s.binary_search(&pos).is_ok()) {
                continue;
            }
            let id = &c.order[pos];
            let l = &c.items[id];
            let status = self.inventory.state(id);
            if state.is_some_and(|s| s != status) {
                continue;
            }
            let can_start = status != "done" && self.blocked(id).is_empty();
            if ready.is_some_and(|b| b != can_start) {
                continue;
            }
            rows.push(json!([id, status, can_start, l.output]))
        }
        Some(rows)
    }
}

#[test]
fn exact_compound_filters_and_reverse_dependencies() {
    let g = Graph::default();
    let a = g
        .find_plan(
            "find",
            &json!({"term":["receipt","scope"],"reference":"wtn#reconcile","state":"planned"}),
        )
        .unwrap();
    assert!(
        a.iter()
            .any(|r| r[0] == "wtn-zyme#recovery_step.receipt_scope_match")
    );
    assert!(a.iter().all(|r| r[2] == false));
    let b = g
        .find_plan(
            "find",
            &json!({"needs":"wtn-zyme#recovery_step.review_recovery_capsule"}),
        )
        .unwrap();
    assert_eq!(b.len(), 1);
    assert_eq!(b[0][0], "wtn-zyme#recovery_step.receipt_scope_match");
    assert!(g.find_plan("find", &json!("receip")).unwrap().is_empty());
    assert!(!g.find_plan("terms", &json!("receip")).unwrap().is_empty());
    for bad in [
        json!({}),
        json!({"term":["read","read"]}),
        json!({"typo":1}),
        json!({"term":"read","state":"pending"}),
    ] {
        assert!(g.find_plan("find", &bad).is_none());
    }
}

impl Graph {
    pub fn lookup(&self, key: &Value) -> Option<Vec<Value>> {
        let word = key.as_str()?;
        if word.is_empty()
            || word.len() > 160
            || !word
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".#_-".contains(&b))
        {
            return None;
        }
        let c = catalog();
        let inv = &self.inventory;
        let matched = |id: &str| {
            id == word
                || id.split_once('#').is_some_and(|(_, key)| {
                    key == word || key.split(['_', '-', '.']).any(|k| k == word)
                })
        };
        let mut current = Vec::new();
        let mut historical = Vec::new();
        let bound = |id: &str| {
            inv.tasks.get(word).is_some_and(|set| set.contains(id)) && inv.live.contains_key(id)
        };
        for (id, kind) in &inv.live {
            if matched(id) || bound(id) {
                current.push(json!(["current", id, kind]));
            }
        }
        for (id, owner) in &inv.historical {
            if matched(id) {
                historical.push(json!(["historical", id, owner]));
            }
        }
        let idx = index();
        let positions: BTreeSet<_> = [
            "term",
            "input",
            "output",
            "outcome",
            "goal",
            "family",
            "decision",
            "needs",
            "reference",
            "metric",
        ]
        .iter()
        .filter_map(|f| idx[*f].get(word))
        .flatten()
        .copied()
        .collect();
        let mut planned = vec![];
        for (pos, id) in c.order.iter().enumerate() {
            if !positions.contains(&pos) && !matched(id) && !bound(id) {
                continue;
            }
            let family = c.items[id].family;
            let how = if matched(id) {
                "key"
            } else if bound(id) {
                "task_name"
            } else if intents()[family].reference.contains(&word) {
                "reference"
            } else if idx["needs"]
                .get(word)
                .is_some_and(|p| p.binary_search(&pos).is_ok())
            {
                "needs"
            } else {
                "field"
            };
            planned.push(json!([inv.state(id), id, how]));
        }
        let mut rows = vec![
            json!({"current":current.len(),"historical":historical.len(),"targets":planned.len(),
            "match":"exact_id_field_or_token","inferred":false}),
        ];
        if current.is_empty() && planned.is_empty() && historical.is_empty() {
            rows.push(json!(["unknown", "no_registered_reason", ["terms", word]]));
        }
        for row in current {
            let id = row[1].as_str()?;
            let inspect = (id == word || bound(id))
                .then(|| inv.inspection(id))
                .flatten();
            let preview = (id == word || bound(id))
                .then(|| self.bound_task(id))
                .flatten()
                .map(|v| json!(["preview", v[2]]));
            rows.push(row);
            rows.extend(preview);
            rows.extend(inspect);
        }
        rows.extend(planned);
        rows.extend(historical);
        Some(rows)
    }
}

#[test]
fn lookup_separates_reference_from_new_functionality() {
    let mut g = Graph::default();
    g.inventory
        .live
        .insert("wtn#reconcile".into(), "mcp".into());
    let rows = g.lookup(&json!("wtn#reconcile")).unwrap();
    assert_eq!(rows[0]["current"], 1);
    assert_eq!(rows[1], json!(["current", "wtn#reconcile", "mcp"]));
    assert!(rows.iter().any(|r| r[2] == "reference"));
    let rows = g
        .lookup(&json!("wtn-zyme#recovery_step.receipt_scope_match"))
        .unwrap();
    assert_eq!(rows[0]["current"], 0);
    assert_eq!(rows[1][0], "planned");
    assert_eq!(
        g.lookup(&json!("unregistered_capability_x")).unwrap()[1][0],
        "unknown"
    );
}
