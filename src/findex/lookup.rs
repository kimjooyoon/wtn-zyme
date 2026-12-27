use super::*;

fn ports(v: &Value) -> Option<&[Value]> {
    let fields = list(v)?;
    (fields.len() <= 32).then_some(fields)
}

pub(super) fn shape(recipes: &Value, input: &Value, need: &Value) -> Option<Value> {
    let want = ports(input)?
        .iter()
        .map(Value::as_u64)
        .collect::<Option<Vec<_>>>()?;
    let mut outputs = Vec::new();
    for item in ports(need)? {
        let [slot, ty] = row(item)?;
        outputs.push((slot.as_u64().filter(|&i| i < 32)? as usize, ty.as_u64()?));
    }
    let mut live = BTreeSet::new();
    let mut matches = BTreeSet::new();
    for item in list(recipes)? {
        let [key, inputs, result] = row(item)?;
        let key = id(key)?;
        if !live.insert(key) {
            return None;
        }
        let inputs = ports(inputs)?.iter().map(id).collect::<Option<Vec<_>>>()?;
        let mut declared = Vec::new();
        for field in ports(result)? {
            let [ty, linear] = row(field)?;
            declared.push((id(ty)?, linear.as_bool()?));
        }
        let mut consumed = BTreeSet::new();
        if inputs.len() == want.len()
            && want.iter().zip(&inputs).all(|(&a, &b)| a == 0 || a == b)
            && outputs.iter().all(|&(slot, ty)| {
                declared.get(slot).is_some_and(|&(actual, linear)| {
                    (ty == 0 || ty == actual) && (!linear || consumed.insert(slot))
                })
            })
        {
            matches.insert(key);
        }
    }
    Some(json!(matches))
}

fn arity(v: &Value) -> Option<u64> {
    v.as_u64().filter(|n| *n <= 32)
}

pub(super) fn alias(live: &Value, aliases: &Value, query: &Value) -> Option<Value> {
    let [op, inputs, effects] = row(query)?;
    let op = text(op)?;
    let inputs = if inputs.is_null() {
        None
    } else {
        Some(arity(inputs)?)
    };
    let effects = if effects.is_null() {
        None
    } else {
        Some(mask(effects)?)
    };
    let mut signatures = BTreeMap::new();
    for feature in list(live)? {
        let [key, n, bits] = row(feature)?;
        if signatures
            .insert(id(key)?, (arity(n)?, mask(bits)?))
            .is_some()
        {
            return None;
        }
    }
    let mut keys = BTreeMap::new();
    let mut hits = BTreeSet::new();
    for alias in list(aliases)? {
        let [name, target] = row(alias)?;
        let (name, target) = (text(name)?, id(target)?);
        let &(n, bits) = signatures.get(&target)?;
        if keys
            .insert((name, n, bits), target)
            .is_some_and(|prior| prior != target)
        {
            return None;
        }
        if name == op && inputs.is_none_or(|i| i == n) && effects.is_none_or(|b| b == bits) {
            hits.insert((target, n, bits));
        }
    }
    Some(json!({"live":signatures.keys().collect::<Vec<_>>(),"matches":hits}))
}

fn key_names(keys: &Value) -> Option<Vec<&str>> {
    let mut names = Vec::new();
    let mut live = BTreeSet::new();
    for entry in list(keys)? {
        let [name, key] = row(entry)?;
        let name = text(name)?;
        if names.last().is_some_and(|prev| *prev >= name) || !live.insert(id(key)?) {
            return None;
        }
        names.push(name);
    }
    Some(names)
}

fn interval(keys: &[&str], filter: &Value) -> Option<(usize, usize)> {
    let prefix = if filter == "" { "" } else { text(filter)? };
    let start = keys.partition_point(|&s| s < prefix);
    let count = keys[start..].partition_point(|s| s.starts_with(prefix));
    Some((start, start + count))
}

pub(super) fn prefix(keys: &Value, prefixes: &Value) -> Option<Value> {
    let names = key_names(keys)?;
    let ranges = list(prefixes)?
        .iter()
        .map(|p| interval(&names, p))
        .collect::<Option<Vec<_>>>()?;
    Some(json!(ranges))
}

pub(super) fn cursor(
    keys: &Value,
    generation: &Value,
    filter: &Value,
    take: &Value,
    token: &Value,
) -> Option<Value> {
    let (first, end) = interval(&key_names(keys)?, filter)?;
    page(
        json!(["features", id(generation)?, filter, keys]),
        &list(keys)?[first..end],
        take,
        token,
    )
}
