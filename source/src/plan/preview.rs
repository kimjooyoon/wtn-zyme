use super::catalog;
use crate::relations::projection;
use crate::{BTreeMap, Graph, Value, hash, json};
use std::sync::OnceLock;
use wtn_zyme::Agent;

fn examples() -> Option<&'static BTreeMap<String, Value>> {
    static TABLE: OnceLock<Option<BTreeMap<String, Value>>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            let mut out = BTreeMap::new();
            let mut names = std::collections::BTreeSet::new();
            let c = catalog();
            for (i, s) in include_str!("../../../ci/vectors.jsonl")
                .lines()
                .enumerate()
            {
                let row: Value = serde_json::from_str(s).ok()?;
                let id = c.order.get(i)?;
                if row.as_array()?.len() != 5
                    || row[0] != i + 1
                    || row[1] != *id
                    || !names.insert(row[2].as_str()?.to_owned())
                    || !row[3].is_array()
                    || !row[4].is_array()
                    || out.insert(id.clone(), row).is_some()
                {
                    return None;
                }
            }
            Some(out)
        })
        .as_ref()
}

impl Graph {
    pub(super) fn bound_task(&self, id: &str) -> Option<&'static Value> {
        let (sample, relation) = if let Some(row) = examples()?.get(id) {
            (row, "task_name")
        } else {
            (projection::sample(id)?, projection::EDGE)
        };
        let name = sample[2].as_str()?;
        let inv = &self.inventory;
        let ids = inv.tasks.get(name)?;
        let edge = (id.to_string(), relation.to_string(), String::new());
        let mut links = self
            .data
            .edges
            .range(edge..)
            .take_while(|(k, r, _)| k == id && r == relation);
        if !inv.live.contains_key(id)
            || !inv.tools.contains(id)
            || ids.len() != 1
            || !ids.contains(id)
            || links.next()?.2.strip_prefix("task/")? != name
            || links.next().is_some()
        {
            return None;
        }
        Some(sample)
    }

    pub fn preview(&self, key: &Value) -> Option<Vec<Value>> {
        let (word, input, field) = if let Some(k) = key.as_str() {
            (k, &Value::Null, "")
        } else {
            match key.as_array()?.as_slice() {
                [k, args] => (k.as_str()?, args, "result"),
                [k, args, field] => (k.as_str()?, args, field.as_str()?),
                _ => return None,
            }
        };
        let inv = &self.inventory;
        let id = if catalog().items.contains_key(word) || projection::sample(word).is_some() {
            word
        } else if let Some(ids) = inv.tasks.get(word).filter(|x| x.len() == 1) {
            ids.first()?
        } else {
            return Some(vec![json!([
                "hold",
                "exact_task_required",
                ["lookup", word]
            ])]);
        };
        let Some(v) = self.bound_task(id) else {
            return Some(vec![json!(["hold", inv.state(id), ["why", id]])]);
        };
        let op = &v[2];
        let sample = input.is_null();
        let args = if sample { &v[3] } else { input };
        let mut out = vec![];
        if field.is_empty() {
            out.push(json!(["synthetic",id,op,{"authority":[],"dispatch":false,"retry":false}]));
        }
        if field == "inputs" || field.is_empty() {
            out.push(json!(["inputs", op, args]));
            if field == "inputs" {
                return sample.then_some(out);
            }
        } else if !matches!(field, "result" | "seal") {
            return None;
        }
        let data = match Agent::preview_task(op, args) {
            Ok(v) => v,
            Err((fault, where_)) => {
                return Some(vec![json!([
                    "hold",
                    "input",
                    fault,
                    where_,
                    ["preview", [op, null, "inputs"]]
                ])]);
            }
        };
        if sample && data != v[4] {
            return Some(vec![json!(["hold", "oracle", id])]);
        }
        let bytes = serde_json::to_vec(&data).ok()?;
        if field == "seal" || bytes.len() > 3800 {
            let stamp = hash(&serde_json::to_vec(&(&self.epoch, id, op, args, &data)).ok()?);
            out.push(json!(["seal", op, bytes.len(), stamp, ["task", "run", op]]));
        } else {
            out.push(json!(["result", op, data]));
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linked() -> Graph {
        let mut g = Graph::default();
        for (id, v) in examples().unwrap() {
            let name = v[2].as_str().unwrap();
            g.inventory.live.insert(id.clone(), "wire".into());
            g.inventory.tools.insert(id.clone());
            g.inventory
                .tasks
                .entry(name.into())
                .or_default()
                .insert(id.clone());
            g.data.link(id, "task_name", &format!("task/{name}"));
        }
        g
    }
    #[test]
    fn all_pinned_examples_resolve_by_both_keys_with_equal_oracle() {
        let g = linked();
        for (id, v) in examples().unwrap() {
            let rows = g.preview(&json!(id)).unwrap();
            assert_eq!(rows[0][0], "synthetic", "{id}");
            assert_eq!(rows[1][2], v[3]);
            assert_eq!(rows[2], g.preview(&json!([v[2], v[3]])).unwrap()[0]);
            if rows[2][0] == "result" {
                assert_eq!(rows[2][2], v[4]);
            } else {
                assert_eq!(rows[2][0], "seal");
            }
        }
    }
    #[test]
    fn exact_graph_only_and_seal_binds_snapshot() {
        let mut g = linked();
        let (id, v) = examples().unwrap().first_key_value().unwrap();
        let key = json!([id, null, "seal"]);
        let before = g.preview(&key).unwrap();
        g.epoch = "other".into();
        assert_ne!(before, g.preview(&key).unwrap());
        assert_eq!(g.preview(&json!([id, []])).unwrap()[0][0], "hold");
        for key in ["buy", "pay", "recover", "read", "task", "wtn#read"] {
            assert_eq!(g.preview(&json!(key)).unwrap()[0][0], "hold");
        }
        g.data.link(id, "task_name", "task/other");
        assert_eq!(g.preview(&v[2]).unwrap()[0][0], "hold");
    }
}
