use super::*;

fn metric(v: &Value) -> Option<&str> {
    v.as_str()
        .filter(|s| matches!(*s, "time" | "memory" | "bytes" | "calls"))
}

fn bounds(v: &Value) -> Option<i64> {
    v.as_i64().filter(|n| n.unsigned_abs() <= MAX)
}

fn delta(before: &Value, after: &Value) -> Option<(i64, i64)> {
    let base = id(before)? as i64;
    let change = (nat(after)? as i64 - base) * 10_000;
    Some((change.div_euclid(base), -(-change).div_euclid(base)))
}

pub(super) fn forecast(f: &Value, observed: &Value) -> Option<Value> {
    let mut expected = BTreeMap::new();
    for item in list(f, LIMIT)? {
        let [edge, name, lo, hi] = row(item)?;
        let range = (bounds(lo)?, bounds(hi)?);
        if range.0 > range.1 || expected.insert((id(edge)?, metric(name)?), range).is_some() {
            return None;
        }
    }
    if expected.is_empty() {
        return None;
    }
    let mut seen = BTreeSet::new();
    let mut deltas = Vec::new();
    let mut issues = Vec::new();
    for sample in list(observed, LIMIT)? {
        let [edge, name, a, b] = row(sample)?;
        let key = (id(edge)?, metric(name)?);
        if !seen.insert(key) {
            return None;
        }
        let (lo, hi) = delta(a, b)?;
        deltas.push((key.0, key.1, lo, hi));
        let reason = match expected.remove(&key) {
            None => "unpredicted",
            Some((min, max)) if lo < min || hi > max => "outside",
            _ => continue,
        };
        issues.push((key.0, key.1, reason));
    }
    issues.extend(expected.keys().map(|&(k, m)| (k, m, "missing")));
    issues.sort_unstable();
    deltas.sort_unstable();
    Some(json!([
        if issues.is_empty() {
            "within"
        } else {
            "review"
        },
        deltas,
        issues
    ]))
}

pub(super) fn band(v: &Value) -> Option<Value> {
    let mut seen = Ids::new();
    let (mut low, mut high) = (i64::MAX, i64::MIN);
    for pair in list(v, 128)? {
        let [k, a, b] = row(pair)?;
        if !seen.insert(id(k)?) {
            return None;
        }
        let (lo, hi) = delta(a, b)?;
        low = low.min(lo);
        high = high.max(hi);
    }
    if seen.is_empty() {
        return Some(json!(["inconclusive", null, null]));
    }
    let label = if seen.len() < 5 || high - low > 300 {
        "inconclusive"
    } else if high < 300 {
        "stable"
    } else if low > 300 {
        "regression"
    } else {
        "inconclusive"
    };
    Some(json!([label, low, high]))
}
