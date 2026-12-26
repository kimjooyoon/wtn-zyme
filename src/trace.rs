use crate::{
    Agent, R,
    library::{array, hash},
};
use serde_json::{Value, json};
use std::collections::BTreeSet;

fn resolve(
    v: &Value,
    rows: &[Value],
    edges: &mut BTreeSet<usize>,
    budget: &mut usize,
    depth: usize,
) -> R<Value> {
    let bad = (36, rows.len());
    if depth > 64 {
        return Err(bad);
    }
    *budget = budget.checked_sub(1).ok_or(bad)?;
    match v {
        Value::Object(map) if map.len() == 1 && map.contains_key("0") => {
            let path = array(&map["0"], rows.len())?;
            let index = |k: &Value| k.as_u64().and_then(|n| usize::try_from(n).ok()).ok_or(bad);
            let (head, tail) = path.split_first().ok_or(bad)?;
            let id = index(head)?;
            edges.insert(id);
            let mut value = &rows.get(id).ok_or(bad)?[4];
            for k in tail {
                value = value.get(index(k)?).ok_or(bad)?;
            }
            let len = serde_json::to_vec(value).unwrap().len();
            *budget = budget.checked_sub(len).ok_or(bad)?;
            Ok(value.clone())
        }
        Value::Object(map) => Ok(Value::Object(
            map.iter()
                .map(|(k, x)| Ok((k.clone(), resolve(x, rows, edges, budget, depth + 1)?)))
                .collect::<R<_>>()?,
        )),
        Value::Array(items) => Ok(Value::Array(
            items
                .iter()
                .map(|x| resolve(x, rows, edges, budget, depth + 1))
                .collect::<R<_>>()?,
        )),
        _ => Ok(v.clone()),
    }
}

pub(super) fn replay(script: &Value, expected: Option<&Value>) -> R<Value> {
    let frames = array(script, 0)?;
    if !(1..=64).contains(&frames.len()) || serde_json::to_vec(script).unwrap().len() > 1 << 20 {
        return Err((4, frames.len()));
    }
    let mut agent = Agent::open(None)?;
    let mut rows = vec![];
    let mut budget: usize = 4 << 20;
    for (id, f) in frames.iter().enumerate() {
        let mut edges = BTreeSet::new();
        let frame = resolve(f, &rows, &mut edges, &mut budget, 0)?;
        let args = array(&frame, id)?;
        if matches!(
            args.first().and_then(Value::as_u64),
            Some(31 | 32 | 37 | 42 | 43)
        ) {
            return Err((36, id));
        }
        let reply = agent
            .request(&frame)
            .unwrap_or_else(|(e, i)| json!([-1, e, i]));
        let size = serde_json::to_vec(&reply).unwrap().len();
        budget = budget.checked_sub(size).ok_or((4, id))?;
        rows.push(json!([id, edges, hash(&frame), hash(&reply), reply]));
    }
    let key = hash(&json!([1, script, rows]));
    if let Some(want) = expected {
        if *want != key {
            return Err((31, 0));
        }
        Ok(json!([32, key, rows.len()]))
    } else {
        Ok(json!([31, key, rows]))
    }
}
