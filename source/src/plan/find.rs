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
        let mut lists: Vec<&[usize]> = vec![];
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
        if lists.is_empty() {
            return None;
        }
        lists.sort_by_key(|s| s.len());
        let c = catalog();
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
