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
            || !(2..=8192).contains(&raw.len())
            || !raw.len().is_multiple_of(2)
            || !raw
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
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
        Some(match String::from_utf8(hex::decode(self.raw).ok()?) {
            Ok(s) => Value::String(s),
            Err(_) => json!({"hex":self.raw}),
        })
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
        let mut used = 2;
        let mut items = Vec::new();
        for (i, anchor) in self.anchors(start, mode.same).into_iter().enumerate() {
            let item = self.item(start, i, anchor, mode)?;
            let next = used + usize::from(i != 0) + serde_json::to_vec(&item).ok()?.len();
            if next > limit.min((1 << 18) - 256) {
                if i == 0 {
                    return Some((items, next));
                }
                break;
            }
            used = next;
            items.push(item);
        }
        Some((items, used))
    }

    pub fn prefix(&self, mode: Mode, prior: &Value, limit: usize) -> Option<Value> {
        let start = self.resume(mode, prior)?;
        let (items, bytes) = self.fit(start, mode, limit)?;
        if items.is_empty() {
            return Some(json!({"hold":"oversize_head","required":bytes}));
        }
        let count = items.len();
        let next = (start + count < self.rows.len()).then_some(count);
        Some(json!({"items":items,"bytes":bytes,"count":count,"next_index":next}))
    }
}
