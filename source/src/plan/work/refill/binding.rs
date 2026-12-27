use super::super::claims;
use super::{pair, refill_rows};
use crate::{Graph, Value};

fn receipt(rows: &[Value]) -> Option<&Value> {
    if let Some(state) = rows.first()?.get("resume") {
        return Some(state);
    }
    let [tag, state] = rows.last()?.as_array()?.as_slice() else {
        return None;
    };
    (tag == "resume").then_some(state)
}

pub(in crate::plan::work) fn handoff(g: &Graph, args: &[Value]) -> Option<Vec<Value>> {
    let (state, lane, changes) = match args {
        [state, lane] => (state, lane, None),
        [state, lane, paths] => (state, lane, Some(paths.as_array()?.as_slice())),
        _ => return None,
    };
    let (worker, id) = pair(lane)?;
    let leader = id.checked_sub(1)?;
    let (_, fields) = state.as_array()?.split_last()?;
    let batch = refill_rows(g, fields, None)?;
    let canonical = receipt(&batch.rows)?;
    if canonical != state || !canonical.get(3)?.as_array()?.contains(lane) {
        return None;
    }
    let ranks = batch
        .groups
        .into_iter()
        .find(|ranks| ranks.iter().min() == Some(&leader))?;
    let mut rows = claims::paths(g, &ranks, lane, worker, changes)?;
    if let Some(header) = rows.first_mut()?.as_object_mut() {
        header.insert("group".into(), Value::from(id));
    }
    Some(rows)
}
