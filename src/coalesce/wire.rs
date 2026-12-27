use crate::Value;
use std::collections::BTreeSet;

pub(crate) use crate::findex::{id, row};

pub(crate) type Key = (u64, u64);

pub(crate) fn key(v: &Value) -> Option<Key> {
    let [scope, item] = row(v)?;
    Some((id(scope)?, id(item)?))
}

pub(crate) fn bounded(v: &Value, min: u64, max: u64) -> Option<u64> {
    v.as_u64().filter(|n| (min..=max).contains(n))
}

pub(crate) fn rows(v: &Value, min: usize, max: usize) -> Option<&[Value]> {
    let list = v.as_array()?;
    (min..=max).contains(&list.len()).then_some(list)
}

pub(crate) fn keys(v: &Value, min: usize) -> Option<BTreeSet<Key>> {
    let mut out = BTreeSet::new();
    for entry in rows(v, min, 64)? {
        if !out.insert(key(entry)?) {
            return None;
        }
    }
    Some(out)
}

pub(crate) fn same_scope<'a>(keys: impl Iterator<Item = &'a Key>) -> Option<()> {
    let mut scopes = keys.map(|k| k.0);
    let first = scopes.next()?;
    scopes.all(|s| s == first).then_some(())
}
