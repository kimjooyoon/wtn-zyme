use super::*;

struct Definition {
    module: Id,
    pin: Id,
    range: std::ops::Range<u64>,
    parent: Option<(Id, u64)>,
}

pub(super) fn origin(defs: &Value, tokens: &Value) -> Option<Value> {
    Origins::parse(defs)?.query(tokens)
}

pub(crate) struct Origins(BTreeMap<Id, Definition>);
impl Origins {
    pub(crate) fn parse(defs: &Value) -> Option<Self> {
        let mut ranges = BTreeMap::new();
        let mut modules = BTreeMap::new();
        for item in list(defs)? {
            let [key, module, pin, lo, hi, from] = row(item)?;
            let (key, module, pin) = (id(key)?, id(module)?, id(pin)?);
            let range = lo.as_u64()?..hi.as_u64()?;
            let parent = if from.is_null() {
                None
            } else {
                let [caller, site] = row(from)?;
                Some((id(caller)?, site.as_u64()?))
            };
            if range.is_empty()
                || modules.insert(module, pin).is_some_and(|old| old != pin)
                || ranges
                    .insert(
                        key,
                        Definition {
                            module,
                            pin,
                            range,
                            parent,
                        },
                    )
                    .is_some()
            {
                return None;
            }
        }
        for def in ranges.values() {
            let mut next = def.parent;
            let mut depth = 0;
            while let Some((caller, site)) = next {
                depth += 1;
                let outer = ranges.get(&caller)?;
                if depth >= ranges.len() || !outer.range.contains(&site) {
                    return None;
                }
                next = outer.parent;
            }
        }
        Some(Self(ranges))
    }
    pub(crate) fn query(&self, tokens: &Value) -> Option<Value> {
        let ranges = &self.0;
        let mut traces = Vec::new();
        let mut budget = 1024_usize;
        for token in list(tokens)? {
            let [key, offset] = row(token)?;
            let mut at = Some((id(key)?, offset.as_u64()?));
            let mut trace = Vec::new();
            while let Some((key, offset)) = at {
                budget = budget.checked_sub(1)?;
                let d = ranges.get(&key)?;
                if !d.range.contains(&offset) {
                    return None;
                }
                trace.push([key, d.module, d.pin, offset]);
                at = d.parent;
            }
            traces.push(trace);
        }
        Some(json!(traces))
    }
}

pub(super) fn owner(modules: &Value, live: &Value, links: &Value, query: &Value) -> Option<Value> {
    let [path, pin] = row(query)?;
    let wanted = (text(path)?, id(pin)?);
    let locks = pins(live)?;
    let mut all = BTreeSet::new();
    let mut current = BTreeSet::new();
    let mut paths = BTreeSet::new();
    let mut hit = None;
    for module in list(modules)? {
        let [key, owner, pin, path] = row(module)?;
        let (key, owner, pin, path) = (id(key)?, id(owner)?, id(pin)?, text(path)?);
        if !all.insert(key) || !paths.insert((owner, pin, path)) {
            return None;
        }
        if locks.get(&owner)? == &pin {
            current.insert(key);
            if wanted == (path, pin) && hit.replace((owner, key)).is_some() {
                return None;
            }
        }
    }
    let imports = imports(links, &all)?;
    let Some((owner, key)) = hit else {
        return Some(Value::Null);
    };
    let active = imports
        .into_iter()
        .filter(|(a, b)| current.contains(a) && current.contains(b));
    let mut callers = graph::upstream(active, BTreeSet::from([key]));
    callers.remove(&key);
    Some(json!([owner, callers]))
}

pub(super) fn epoch(
    versions: &Value,
    head: &Value,
    readers: &Value,
    released: &Value,
) -> Option<Value> {
    let versions = pins(versions)?;
    let head = id(head)?;
    if versions.keys().next_back() != Some(&head) {
        return None;
    }
    let mut released = ids(released)?;
    let mut handles = BTreeSet::new();
    let mut retain = BTreeSet::from([head]);
    for reader in list(readers)? {
        let [handle, epoch, root] = row(reader)?;
        let (handle, epoch, root) = (id(handle)?, id(epoch)?, id(root)?);
        if !handles.insert(handle) || versions.get(&epoch)? != &root {
            return None;
        }
        if !released.remove(&handle) {
            retain.insert(epoch);
        }
    }
    if !released.is_empty() {
        return None;
    }
    let drain: Vec<_> = versions.keys().filter(|k| !retain.contains(*k)).collect();
    Some(json!({"retain":retain,"drain":drain}))
}
