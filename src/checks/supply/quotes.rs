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

pub(crate) fn series(pair: &Value, code: &Value) -> R<Value> {
    let text = slots::expand(pair, code).ok_or((27, 0))?;
    let plan = slots::compile(text.split('\n')).map_err(|i| (27, i))?;
    let req = json!([65, 4, pair, code]);
    let wire = req.to_string().len() + 1;
    if wire > slots::FRAME {
        return Err((27, 0));
    }
    let unique = plan.first.len();
    Ok(json!([
        65,
        4,
        hash(&req),
        [plan.order.len(), unique, unique >= slots::SHARE],
        [text.len() + 1, wire],
        false,
        false
    ]))
}

pub(crate) fn trace(request: &Value, receipt: &Value, packet: &Value) -> R<Value> {
    let [op, mode, pair, code] = list(request)? else {
        return Err((27, 0));
    };
    let [kind, version, seal, count, packed, output] = list(receipt)? else {
        return Err((27, 0));
    };
    if *op != 65
        || *mode != 4
        || *kind != 65
        || *version != 1
        || *seal != hash(request)
        || output != packet
        || artifact(packet)? > 1 << 20
    {
        return Err((31, 0));
    }
    let text = slots::expand(pair, code).ok_or((27, 0))?;
    let plan = slots::compile(text.split('\n')).map_err(|i| (27, i))?;
    let len = plan.order.len();
    if *count != len || !pin(packed, len.div_ceil(4) * 2) {
        return Err((27, 0));
    }
    let bytes = hex::decode(packed.as_str().ok_or((27, 0))?).map_err(|_| (27, 0))?;
    if !len.is_multiple_of(4) && bytes[len / 4] >> (2 * (len % 4)) != 0 {
        return Err((31, len));
    }
    let mut path = Vec::with_capacity(len);
    let mut totals = [0u16; 4];
    let mut fresh = None;
    let mut seen = vec![None; plan.first.len()];
    for (i, &slot) in plan.order.iter().enumerate() {
        let tag = bytes[i / 4] >> (2 * (i % 4)) & 3;
        let prev = &mut seen[slot as usize];
        let from = match (tag, *prev) {
            (0, None) => {
                fresh = Some(i);
                *prev = Some(true);
                i
            }
            (1, None) if plan.first.len() >= slots::SHARE => {
                *prev = Some(true);
                fresh.ok_or((31, i))?
            }
            (2, Some(true)) => plan.first[slot as usize] as usize,
            (3, None | Some(false)) => {
                *prev = Some(false);
                i
            }
            _ => return Err((31, i)),
        };
        totals[tag as usize] += 1;
        path.push([tag as usize, from]);
    }
    Ok(json!([65, 5, seal, totals, path, false, false]))
}

pub(super) fn artifact(v: &Value) -> R<u64> {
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
    let [request, seal, exe, packets, rest @ ..] = list(scope)? else {
        return Err((27, 0));
    };
    let [op, version, revision, names] = list(request)? else {
        return Err((27, 0));
    };
    let [left, right] = list(packets)? else {
        return Err((27, 0));
    };
    let compiled = match (version.as_u64(), rest) {
        (Some(3), []) => plan(revision, names)?,
        (Some(4), [receipt]) => trace(request, receipt, left)?,
        _ => return Err((27, 0)),
    };
    if *op != 65 || compiled[2] != *seal || left != right || artifact(left)? > 1 << 20 {
        return Err((31, 0));
    }
    paired(3, scope, rows, exe)
}

pub(super) fn paired(kind: u8, scope: &Value, rows: &Value, exe: &Value) -> R<Value> {
    let [old, new] = list(exe)? else {
        return Err((27, 0));
    };
    if old[1] == new[1] {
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
        kind,
        u8::from(flags == [0, 0]),
        flags,
        hash(&json!([67, kind, scope, rows])),
        metrics,
        false
    ]))
}
