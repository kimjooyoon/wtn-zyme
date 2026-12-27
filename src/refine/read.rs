use super::*;

fn value([rev, balance, last]: State, kind: &str) -> u64 {
    match kind {
        "revision" => rev,
        "balance" => balance,
        _ => last,
    }
}

fn expected(state: State, kind: &str, class: &str) -> Value {
    match class {
        "visible" => json!(["value", value(state, kind)]),
        "stale" => json!(["refresh"]),
        _ => json!([class]),
    }
}

pub(super) fn frontier(
    state: &Value,
    names: &Value,
    keys: &Value,
    checks: &Value,
) -> Option<Value> {
    let state = triple(state)?;
    let mut names = fields(names)?;
    names.sort_unstable();
    let keys = ids(keys)?;
    if keys.is_empty() {
        return None;
    }
    let classes = ["visible", "missing", "hidden", "stale"];
    let mut cases = BTreeMap::new();
    let mut wrong = 0;
    for check in list(checks, 768)? {
        let [name, key, class, reply] = row(check)?;
        let (name, key, class) = (field(name)?, id(key)?, class.as_str()?);
        if !names.contains(&name) || !keys.contains(&key) || !classes.contains(&class) {
            return None;
        }
        match list(reply, 2)? {
            [tag, n] if tag == "value" => {
                nat(n)?;
            }
            [tag] if matches!(tag.as_str()?, "hidden" | "missing" | "refresh" | "unknown") => {}
            _ => return None,
        }
        let matched = expected(state, name, class) == *reply;
        if !matched && reply[0] != "unknown" {
            wrong += 1
        }
        if cases.insert((name, key, class), matched).is_some() {
            return None;
        }
    }
    let total = names.len() * keys.len() * 4;
    let covered = cases.values().filter(|&&ok| ok).count();
    let mut gaps = Vec::new();
    for name in names {
        'next: for &key in &keys {
            for class in classes {
                if cases.get(&(name, key, class)) != Some(&true) {
                    gaps.push((name, key, class));
                    break 'next;
                }
            }
        }
    }
    Some(json!([covered * 10000 / total, gaps, wrong]))
}

fn stamp(head: u64, key: Id, fields: &[&str], values: &Value) -> String {
    hash(&json!(["zyme.read", 1, head, key, fields, values]))
}

pub(super) fn project(snapshot: &Value, key: &Value, requested: &Value) -> Option<Value> {
    let [head, entries] = row(snapshot)?;
    let (head, key, names) = (nat(head)?, id(key)?, fields(requested)?);
    let mut seen = Ids::new();
    let mut data = json!("missing");
    for entry in list(entries, LIMIT)? {
        let [k, shown, b, l] = row(entry)?;
        let (k, shown) = (id(k)?, shown.as_bool()?);
        let state = [head, nat(b)?, nat(l)?];
        if !seen.insert(k) {
            return None;
        }
        if k == key {
            data = if shown {
                json!(
                    names
                        .iter()
                        .map(|kind| value(state, kind))
                        .collect::<Vec<_>>()
                )
            } else {
                json!("hidden")
            };
        }
    }
    Some(json!([
        head,
        key,
        names,
        data,
        stamp(head, key, &names, &data)
    ]))
}

pub(super) fn resolve(projection: &Value, query: &Value, live: &Value) -> Option<Value> {
    let [head, key, requested, data, pin] = row(projection)?;
    let (head, key, names) = (nat(head)?, id(key)?, fields(requested)?);
    let [rev, who, kind] = row(query)?;
    let (rev, who, kind, live) = (nat(rev)?, id(who)?, field(kind)?, nat(live)?);
    let observed = match data.as_str() {
        Some("hidden" | "missing") => json!([data]),
        None => {
            let values = list(data, 3)?;
            if values.len() != names.len() {
                return None;
            }
            for (n, v) in names.iter().zip(values) {
                let n_value = nat(v)?;
                if *n == "revision" && n_value != head {
                    return None;
                }
            }
            match names.iter().position(|&n| n == kind) {
                Some(i) => json!(["value", values[i]]),
                None => json!(["refresh"]),
            }
        }
        _ => return None,
    };
    let seal = hex(pin, 64)?;
    if head != rev
        || head != live
        || who != key
        || !names.contains(&kind)
        || seal != stamp(head, key, &names, data)
    {
        return Some(json!(["refresh"]));
    }
    Some(observed)
}

fn image(v: &Value) -> Option<(&str, &str, &str)> {
    let [ledger, permissions, cache] = row(v)?;
    Some((hex(ledger, 64)?, hex(permissions, 64)?, hex(cache, 64)?))
}

pub(super) fn pure(before: &Value, ops: &Value) -> Option<Value> {
    let state = image(before)?;
    let mut seen = Ids::new();
    let mut admitted = vec![];
    let mut excluded = vec![];
    for item in list(ops, LIMIT)? {
        let [k, kind, after] = row(item)?;
        let (k, kind) = (id(k)?, kind.as_str()?);
        if !seen.insert(k) || !matches!(kind, "read" | "cache_read" | "debit" | "replay") {
            return None;
        }
        let changed = if after.is_null() {
            None
        } else {
            Some(image(after)?)
        };
        let cause = match changed {
            _ if matches!(kind, "debit" | "replay") => "effect",
            None => "unknown",
            Some(a) if a.0 != state.0 => "ledger",
            Some(a) if a.1 != state.1 => "permissions",
            Some(a) if a.2 != state.2 && kind == "read" => "cache",
            _ => {
                admitted.push(k);
                continue;
            }
        };
        excluded.push((k, cause));
    }
    Some(json!([admitted, excluded]))
}
