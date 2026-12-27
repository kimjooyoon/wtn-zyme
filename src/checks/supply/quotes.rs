use super::{R, Value, hash, json, list, n, pin, slots};

pub(crate) fn plan(revision: &Value, names: &Value) -> R<Value> {
    if !pin(revision, 64) {
        return Err((27, 0));
    }
    let rows = list(names)?;
    let plan =
        slots::compile(rows.iter().map(|v| v.as_str().unwrap_or(""))).map_err(|i| (27, i))?;
    let id = hash(&json!([65, 3, revision, names]));
    let shape = [plan.order.len(), plan.first.len()];
    Ok(json!([
        65, 3, id, plan.first, plan.order, plan.uses, false, shape
    ]))
}

fn artifact(v: &Value) -> R<u64> {
    let [bytes, id] = list(v)? else {
        return Err((27, 0));
    };
    let size = n(bytes)?;
    if size == 0 || !pin(id, 64) {
        return Err((27, 0));
    }
    Ok(size)
}

fn samples<const N: usize>(v: &Value) -> R<[u64; N]> {
    let mut values = super::numbers::<N>(v)?;
    if values.iter().any(|&x| x == 0 || x > u64::MAX / 103) {
        return Err((27, 0));
    }
    values.sort_unstable();
    Ok(values)
}

fn measure(obs: &Value, exe: &Value) -> R<Value> {
    let [elapsed, peaks] = list(obs)? else {
        return Err((27, 0));
    };
    let time = samples::<20>(elapsed)?;
    let rss = samples::<5>(peaks)?;
    Ok(json!([time[10], time[18], rss[4], artifact(exe)?]))
}

pub(crate) fn route(scope: &Value, rows: &Value) -> R<Value> {
    let [request, seal, exe, packets] = list(scope)? else {
        return Err((27, 0));
    };
    let [op, version, revision, names] = list(request)? else {
        return Err((27, 0));
    };
    let [old, new] = list(exe)? else {
        return Err((27, 0));
    };
    let [left, right] = list(packets)? else {
        return Err((27, 0));
    };
    if *op != 65
        || *version != 3
        || plan(revision, names)?[2] != *seal
        || left != right
        || artifact(left)? > 1 << 20
        || old[1] == new[1]
    {
        return Err((31, 0));
    }
    let [sample, holdout] = list(rows)? else {
        return Err((27, 0));
    };
    if sample == holdout {
        return Err((31, 1));
    }
    let mut flags = [0; 2];
    let mut metrics = Vec::new();
    for (i, window) in [sample, holdout].into_iter().enumerate() {
        let [a, b] = list(window)? else {
            return Err((27, i));
        };
        let pair = json!([measure(a, old)?, measure(b, new)?]);
        flags[i] = super::super::delivery::compare::<2>(&pair)?;
        metrics.push(pair);
    }
    Ok(json!([
        67,
        3,
        u8::from(flags == [0, 0]),
        flags,
        hash(&json!([67, 3, scope, rows])),
        metrics,
        false
    ]))
}
