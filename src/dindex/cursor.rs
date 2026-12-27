use super::{BTreeMap, BTreeSet, Mode, Page, Value, hash, json, list, number};

impl Page<'_> {
    fn token(&self, mode: Mode, pos: usize) -> String {
        let orders = self
            .rows
            .iter()
            .map(|r| (r.id, r.visible.then_some((r.at, r.raw))))
            .collect::<Vec<_>>();
        hash(&json!([
            "delivery_index/1",
            self.stamp,
            mode.original,
            mode.same,
            pos,
            orders
        ]))
    }

    pub(super) fn resume(&self, mode: Mode, prior: &Value) -> Option<usize> {
        if prior.is_null() {
            return Some(0);
        }
        let [position, token] = prior.as_array()?.as_slice() else {
            return None;
        };
        let pos = number(position)?;
        ((1..self.rows.len()).contains(&pos) && token.as_str()? == self.token(mode, pos))
            .then_some(pos)
    }

    pub(super) fn advance(
        &self,
        mode: Mode,
        prior: &Value,
        limit: usize,
        accepted: usize,
    ) -> Option<Value> {
        let start = self.resume(mode, prior)?;
        let (items, _) = self.fit(start, mode, limit)?;
        if accepted == 0 || accepted != items.len() {
            return None;
        }
        let next = start + accepted;
        Some(if next == self.rows.len() {
            Value::Null
        } else {
            json!([next, self.token(mode, next)])
        })
    }

    pub(super) fn missing(&self, mode: Mode, prior: &Value, cached: &Value) -> Option<Value> {
        let start = self.resume(mode, prior)?;
        let anchors = self.anchors(start, mode.same);
        let mut seen = BTreeSet::new();
        let mut cached_at = BTreeMap::new();
        for entry in list(cached, 0, anchors.len())? {
            let [at, stamp, id, origin, hex] = entry.as_array()?.as_slice() else {
                return None;
            };
            let index = number(at)?;
            let local = index.checked_sub(start)?;
            let row = self.rows.get(index)?;
            if !row.visible
                || stamp != self.stamp
                || id.as_str()? != row.id
                || origin.as_u64()? != row.at
                || hex.as_str()? != row.raw
                || !seen.insert(index)
            {
                return None;
            }
            let anchor = anchors[local]?;
            let slot = cached_at.entry(anchor).or_insert(local);
            *slot = (*slot).min(local);
        }
        let mut ranges: Vec<[usize; 2]> = Vec::new();
        let mut slots: Vec<Value> = Vec::new();
        for (i, anchor) in anchors.into_iter().enumerate() {
            let item = match anchor {
                None => Value::Null,
                Some(k) if k != i => slots[k].clone(),
                Some(k) if cached_at.contains_key(&k) => json!(["cache", cached_at[&k]]),
                Some(_) => {
                    let pos = start + i;
                    if let Some(last) = ranges.last_mut().filter(|r| r[1] == pos) {
                        last[1] += 1;
                    } else {
                        ranges.push([pos, pos + 1]);
                    }
                    let n = ranges.len() - 1;
                    json!(["read", n, pos - ranges[n][0]])
                }
            };
            slots.push(item);
        }
        Some(json!({"ranges":ranges,"slots":slots}))
    }

    pub(super) fn expand(&self, mode: Mode, prior: &Value, items: &Value) -> Option<Value> {
        let start = self.resume(mode, prior)?;
        let anchors = self.anchors(start, mode.same);
        let items = list(items, 1, anchors.len())?;
        let mut expanded = Vec::new();
        for (i, item) in items.iter().enumerate() {
            let row = &self.rows[start + i];
            match anchors[i] {
                None if item.is_null() => expanded.push(None),
                Some(k) if k == i && *item == row.literal(mode)? => expanded.push(Some(row.raw)),
                Some(k) if k < i && number(item)? == k && anchors[k] == Some(k) => {
                    expanded.push(expanded[k]);
                }
                _ => return None,
            }
        }
        Some(json!(expanded))
    }
}
