use super::{BTreeSet, R, Value, hash, json, list, n, pin, slots};

struct Summary<'a> {
    counts: [u64; 3],
    unknown: u64,
    saved: i64,
    names: Vec<&'a str>,
    omitted: u64,
}

fn summary(value: &Value) -> R<Summary<'_>> {
    let obj = value.as_object().ok_or((27, 0))?;
    let mut counts = [0; 3];
    for (i, key) in ["increased", "decreased", "unchanged"].iter().enumerate() {
        counts[i] = n(&value[key])?;
    }
    let unknown = obj.get("unknown").map(n).transpose()?.unwrap_or(0);
    let saved = value["net_saved"].as_i64().ok_or((27, 0))?;
    let first = list(&value["first"])?;
    let total = counts
        .iter()
        .try_fold(0u64, |s, c| s.checked_add(*c))
        .ok_or((27, 0))?;
    if obj.len() != 5 + usize::from(obj.contains_key("unknown"))
        || !matches!(total.checked_add(unknown), Some(1..=4_294_967_295))
        || first.len() as u64 != total.min(50)
    {
        return Err((27, 0));
    }
    let mut seen = BTreeSet::new();
    let mut names = Vec::with_capacity(first.len());
    let mut remaining = counts;
    let mut delta = i128::from(saved);
    for (i, row) in first.iter().enumerate() {
        let [name, l0, l1, e0, e1] = list(row)? else {
            return Err((27, i));
        };
        let name = name.as_str().ok_or((27, i))?;
        let [l0, l1, e0, e1] = [n(l0)?, n(l1)?, n(e0)?, n(e1)?];
        if !seen.insert(name)
            || l0 < e0
            || l1 < e1
            || (l0 == e0 && l1 == e1)
            || (l0 == l1 && e0 == e1)
        {
            return Err((27, i));
        }
        let kind = if e1 > e0 {
            0
        } else if e1 < e0 {
            1
        } else {
            2
        };
        remaining[kind] = remaining[kind].checked_sub(1).ok_or((27, i))?;
        delta -= i128::from(e0) - i128::from(e1);
        names.push(name);
    }
    if !names.is_empty() {
        slots::compile(names.iter().copied()).map_err(|i| (27, i))?;
    }
    let [up, down, _] = remaining.map(i128::from);
    let max = i128::from(u64::MAX);
    if !(down - up * max..=down * max - up).contains(&delta) {
        return Err((27, 0));
    }
    Ok(Summary {
        counts,
        unknown,
        saved,
        names,
        omitted: total - first.len() as u64,
    })
}

pub(super) fn review(revisions: &Value, cap: &Value, signal: &Value) -> R<Value> {
    let [needs, deals] = list(revisions)? else {
        return Err((27, 0));
    };
    if !pin(needs, 64) || !pin(deals, 64) || n(cap)? > 1_000_000_000 {
        return Err((27, 0));
    }
    let (counts, flags, next) = if signal.is_null() {
        (Value::Null, 1, Value::Null)
    } else {
        let s = summary(signal)?;
        let flags = (u8::from(s.unknown > 0) << 1)
            | (u8::from(s.omitted > 0) << 2)
            | (u8::from(s.counts[0] > 0) << 3);
        let next = if s.unknown == 0 && s.omitted == 0 {
            json!([65, 3, needs, s.names])
        } else {
            Value::Null
        };
        (
            json!([s.counts, s.saved, s.unknown, s.omitted]),
            flags,
            next,
        )
    };
    let key = hash(&json!([65, 6, revisions, cap, signal]));
    Ok(json!([65, 6, key, counts, flags, cap, next, false, false]))
}
