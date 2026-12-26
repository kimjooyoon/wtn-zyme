use crate::{
    R,
    library::{Bank, array},
    session::numbers,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn parse(v: &Value) -> R<BTreeMap<u64, [u64; 2]>> {
    let rows = array(v, 0)?;
    if rows.len() > 256 {
        return Err((4, rows.len()));
    }
    let mut out = BTreeMap::new();
    for (i, row) in rows.iter().enumerate() {
        let [id, time, rss] = numbers(row, 3)?.try_into().unwrap();
        if out.insert(id, [time, rss]).is_some() {
            return Err((27, i));
        }
    }
    Ok(out)
}

pub(crate) fn rank(current: &Value, before: &Value) -> R<Value> {
    let current = parse(current)?;
    let previous = parse(before)?;
    let gate: Value = serde_json::from_str(include_str!("../../ci/6.json")).unwrap();
    let rule = Bank::default().product(&gate)?;
    let mut kernel = rule.plan.kernel()?;
    let mut rows = vec![];
    let mut order: [Vec<_>; 4] = std::array::from_fn(|_| vec![]);
    for (id, [time, rss]) in current {
        order[0].push((time, id));
        order[1].push((rss, id));
        let change = if let Some(&[t, b]) = previous.get(&id) {
            let delta = kernel.apply(&[time, rss, t, b])?;
            for (r, &d) in order[2..].iter_mut().zip(delta) {
                if d > 0 {
                    r.push((d, id));
                }
            }
            json!(delta)
        } else {
            Value::Null
        };
        rows.push(json!([id, time, rss, change]));
    }
    for ranking in &mut order {
        ranking.sort_unstable_by(|(v, i), (w, j)| w.cmp(v).then(i.cmp(j)));
    }
    Ok(json!([55, rows, order]))
}
