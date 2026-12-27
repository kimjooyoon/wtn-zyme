use super::{BTreeMap, MAX, Value, json, list, number};

#[derive(Clone, Copy)]
pub(super) struct Mode {
    pub original: bool,
    pub same: bool,
}

impl Mode {
    fn original(v: &Value) -> Option<bool> {
        match v.as_str()? {
            "hex" => Some(false),
            "original" => Some(true),
            _ => None,
        }
    }

    pub fn parse(v: &Value) -> Option<Self> {
        let [format, same] = v.as_array()?.as_slice() else {
            return None;
        };
        Some(Self {
            original: Self::original(format)?,
            same: same.as_bool()?,
        })
    }
}

pub(super) struct Order<'a> {
    pub id: &'a str,
    pub at: u64,
    pub raw: &'a str,
    pub visible: bool,
}

impl<'a> Order<'a> {
    fn load(v: &'a Value) -> Option<Self> {
        let [id, at, raw, visible] = v.as_array()?.as_slice() else {
            return None;
        };
        let id = id.as_str()?;
        let raw = raw.as_str()?;
        if !(1..=500).contains(&id.len())
            || id.contains(['#', '"'])
            || id.chars().any(|c| c.is_whitespace() || c.is_control())
            || !valid_hex(raw)
        {
            return None;
        }
        Some(Self {
            id,
            at: at.as_u64()?,
            raw,
            visible: visible.as_bool()?,
        })
    }

    pub fn literal(&self, mode: Mode) -> Option<Value> {
        if !self.visible {
            return None;
        }
        if !mode.original {
            return Some(json!(self.raw));
        }
        original(self.raw)
    }
}

pub(super) struct Page<'a> {
    pub stamp: &'a Value,
    pub rows: Vec<Order<'a>>,
}

impl<'a> Page<'a> {
    pub fn new(stamp: &'a Value, input: &'a Value) -> Option<Self> {
        let [market, session, actor, revision] = stamp.as_array()?.as_slice() else {
            return None;
        };
        if number(market)? == 0 || number(session)? == 0 || number(revision)? == 0 {
            return None;
        }
        let anonymous = number(actor)? == 0;
        let mut by_offset = BTreeMap::new();
        let mut by_id = BTreeMap::new();
        let mut rows = Vec::new();
        for item in list(input, 1, MAX)? {
            let order = Order::load(item)?;
            let facts = (order.at, order.visible);
            if (anonymous && order.visible)
                || by_offset
                    .insert(order.at, order.raw)
                    .is_some_and(|raw| raw != order.raw)
                || by_id
                    .insert(order.id, facts)
                    .is_some_and(|prior| prior != facts)
            {
                return None;
            }
            rows.push(order);
        }
        Some(Self { stamp, rows })
    }

    pub fn slots(&self) -> Value {
        let mut by_offset = BTreeMap::new();
        let indices: Vec<_> = self
            .rows
            .iter()
            .map(|r| {
                let n = by_offset.len();
                r.visible.then(|| *by_offset.entry(r.at).or_insert(n))
            })
            .collect();
        json!([self.stamp[3], by_offset.len(), indices])
    }

    pub fn mask(&self) -> Value {
        json!(
            self.rows
                .iter()
                .map(|r| r.visible.then_some(r.id))
                .collect::<Vec<_>>()
        )
    }

    pub fn anchors(&self, start: usize, same: bool) -> Vec<Option<usize>> {
        let mut seen = BTreeMap::new();
        self.rows[start..]
            .iter()
            .enumerate()
            .map(|(i, r)| {
                r.visible.then(|| {
                    let source = if same { 0 } else { r.at };
                    *seen.entry((source, r.raw)).or_insert(i)
                })
            })
            .collect()
    }

    fn item(&self, start: usize, index: usize, anchor: Option<usize>, mode: Mode) -> Option<Value> {
        match anchor {
            None => Some(Value::Null),
            Some(first) if first < index => Some(json!(first)),
            _ => self.rows[start + index].literal(mode),
        }
    }

    fn sizes(&self, mode: Mode) -> Option<(Vec<usize>, usize)> {
        let mut costs = Vec::new();
        let mut total = 2;
        for (i, anchor) in self.anchors(0, mode.same).into_iter().enumerate() {
            let item = self.item(0, i, anchor, mode)?;
            let bytes = serde_json::to_vec(&item).ok()?.len();
            total += bytes + usize::from(i != 0);
            costs.push(bytes);
        }
        Some((costs, total))
    }

    pub fn costs(&self, mode: Mode) -> Option<Value> {
        Some(json!(self.sizes(mode)?))
    }

    pub fn select(&self, format: &Value) -> Option<Value> {
        let original = Mode::original(format)?;
        let plain = self
            .sizes(Mode {
                original,
                same: false,
            })?
            .1;
        let merged = self
            .sizes(Mode {
                original,
                same: true,
            })?
            .1;
        Some(json!([
            merged < plain,
            plain.min(merged),
            plain.saturating_sub(merged)
        ]))
    }

    pub fn fit(&self, start: usize, mode: Mode, limit: usize) -> Option<(Vec<Value>, usize)> {
        fit(
            self.anchors(start, mode.same)
                .into_iter()
                .enumerate()
                .map(|(i, anchor)| self.item(start, i, anchor, mode)),
            limit,
        )
    }

    pub fn prefix(&self, mode: Mode, prior: &Value, limit: usize) -> Option<Value> {
        let start = self.resume(mode, prior)?;
        Some(prefix(
            self.fit(start, mode, limit)?,
            self.rows.len() - start,
        ))
    }
}

fn valid_hex(s: &str) -> bool {
    (2..=8192).contains(&s.len())
        && s.len().is_multiple_of(2)
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn original(s: &str) -> Option<Value> {
    Some(match String::from_utf8(hex::decode(s).ok()?) {
        Ok(text) => Value::String(text),
        Err(_) => json!({"hex":s}),
    })
}

fn fit(items: impl Iterator<Item = Option<Value>>, limit: usize) -> Option<(Vec<Value>, usize)> {
    let mut used = 2;
    let mut page = Vec::new();
    for (i, item) in items.enumerate() {
        let item = item?;
        let next = used + usize::from(i != 0) + serde_json::to_vec(&item).ok()?.len();
        if next > limit.min((1 << 18) - 256) {
            if i == 0 {
                return Some((page, next));
            }
            break;
        }
        used = next;
        page.push(item);
    }
    Some((page, used))
}

fn prefix((items, bytes): (Vec<Value>, usize), remaining: usize) -> Value {
    if items.is_empty() {
        return json!({"hold":"oversize_head","required":bytes});
    }
    let count = items.len();
    let next = (count < remaining).then_some(count);
    json!({"items":items,"bytes":bytes,"count":count,"next_index":next})
}

pub(crate) fn retained(
    slots: &[crate::grants::View],
    bodies: &BTreeMap<u64, &str>,
    limit: usize,
) -> Option<Value> {
    if !bodies.values().all(|s| valid_hex(s)) {
        return None;
    }
    for (i, slot) in slots.iter().enumerate() {
        if let Some(at) = slot.literal
            && (at > i
                || slots[at].literal != Some(at)
                || bodies.get(&slot.order)? != bodies.get(&slots[at].order)?)
        {
            return None;
        }
    }
    let items = slots.iter().enumerate().map(|(i, v)| match v.literal {
        None => Some(Value::Null),
        Some(at) if at < i => Some(json!(at)),
        Some(_) => original(bodies.get(&v.order)?),
    });
    Some(prefix(fit(items, limit)?, slots.len()))
}
