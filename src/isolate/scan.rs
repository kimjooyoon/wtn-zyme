use super::*;

fn distinct(keys: &Value) -> Option<Vec<u64>> {
    let mut seen = BTreeSet::new();
    list(keys, 1, MAX)?
        .iter()
        .map(|v| num(v).filter(|k| seen.insert(*k)))
        .collect()
}

impl Root {
    pub(super) fn lookup(&self, keys: &Value) -> Option<Value> {
        let mut results = Vec::new();
        let mut missing = Vec::new();
        for key in list(keys, 1, MAX)? {
            let k = num(key)?;
            let item = self.rows.get(&k);
            if item.is_none() {
                missing.push(k);
            }
            results.push(item);
        }
        Some(json!([self.rev, results, missing]))
    }

    pub(super) fn page(&self, handle: &Value, cursor: &Value, take: &Value) -> Option<Value> {
        let at = self.position(handle, cursor)?;
        let take = positive(take).filter(|n| *n <= MAX as u64)? as usize;
        let rows: Vec<_> = self.rows.values().skip(at).take(take).collect();
        let next = self.cursor(handle, at + rows.len());
        Some(json!([self.rev, rows, next]))
    }

    pub(super) fn range(&self, span: &Value, budget: &Value) -> Option<Value> {
        let (lo, hi) = pair(span)?;
        let (lo, hi) = (num(lo)?, num(hi)?);
        if lo > hi {
            return None;
        }
        let rows: Vec<_> = self.rows.range(lo..hi).map(|(_, row)| row).collect();
        let bytes = serde_json::to_vec(&rows).ok()?.len() as u64;
        let first = rows.first().map(|row| row[0]);
        Some(json!([
            self.rev,
            rows.len(),
            first,
            bytes,
            bytes <= num(budget)?
        ]))
    }

    pub(super) fn project(&self, filter: &Value, columns: &Value) -> Option<Value> {
        let (group, part) = pair(filter)?;
        let group = num(group)?;
        let part = if part.is_null() {
            None
        } else {
            Some(num(part)?)
        };
        let mut cols = Vec::new();
        for field in list(columns, 1, 3)? {
            let col = match field.as_str()? {
                "part" => 1,
                "group" => 2,
                "value" => 3,
                _ => return None,
            };
            if cols.contains(&col) {
                return None;
            }
            cols.push(col);
        }
        let mut index = BTreeMap::<u64, Vec<u64>>::new();
        for &[key, _, g, _] in self.rows.values() {
            index.entry(g).or_default().push(key);
        }
        let mut rows = Vec::new();
        for key in index.get(&group).into_iter().flatten() {
            let row = self.rows.get(key)?;
            if part.is_none_or(|p| p == row[1]) {
                rows.push((key, cols.iter().map(|&i| row[i]).collect::<Vec<_>>()));
            }
        }
        Some(json!([self.rev, rows]))
    }

    pub(super) fn summary(&self, partitions: &Value, groups: &Value) -> Option<Value> {
        let parts: BTreeSet<_> = distinct(partitions)?.into_iter().collect();
        let order = distinct(groups)?;
        let mut totals = BTreeMap::<u64, (u64, u64)>::new();
        for &[_, p, g, n] in self.rows.values() {
            if parts.contains(&p) {
                let bucket = totals.entry(g).or_default();
                bucket.0 += 1;
                bucket.1 = bucket.1.checked_add(n)?;
            }
        }
        let summary: Vec<_> = order
            .into_iter()
            .map(|g| {
                let (count, total) = totals.remove(&g).unwrap_or_default();
                [g, count, total]
            })
            .collect();
        Some(json!([self.rev, summary]))
    }
}

pub(super) fn delta(owner: Host, old: &Value, new: &Value, keys: &Value) -> Option<Value> {
    let load = |v| {
        let (image, handle) = pair(v)?;
        Root::pinned(image, owner, handle)
    };
    let before = load(old)?;
    let after = load(new)?;
    changes(&before, &after, keys)
}

pub(super) fn changes(before: &Root, after: &Root, keys: &Value) -> Option<Value> {
    if after.rev < before.rev || (after.rev == before.rev && before.seal != after.seal) {
        return None;
    }
    let mut added = Vec::new();
    let mut changed = Vec::new();
    let mut removed = Vec::new();
    for key in distinct(keys)? {
        match (before.rows.get(&key), after.rows.get(&key)) {
            (None, Some(row)) => added.push(row),
            (Some(_), None) => removed.push(key),
            (Some(old), Some(new)) if old != new => changed.push(new),
            _ => (),
        }
    }
    Some(
        json!({"from":before.rev,"to":after.rev,"added":added,"changed":changed,"removed":removed}),
    )
}
