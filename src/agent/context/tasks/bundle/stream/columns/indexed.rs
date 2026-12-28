use super::{Agent, BYTES, Batch, FIELDS, Kernel, R, Value, json, length, pack, plain, rows};
use serde::{
    Deserializer,
    de::{DeserializeSeed, Error, SeqAccess, Visitor},
};
use std::{collections::HashMap, fmt};

mod group;
mod keys;

fn unit(n: usize) -> usize {
    if n <= 256 { 1 } else { 2 }
}

enum Pages {
    One((Kernel, usize)),
    Group(Vec<(Kernel, usize)>),
}

impl Pages {
    fn entries(&self) -> &[(Kernel, usize)] {
        match self {
            Self::One(entry) => std::slice::from_ref(entry),
            Self::Group(entries) => entries,
        }
    }
}

const MAX: usize = 512 * FIELDS;

pub(super) fn encode(source: &Value, code: &Value) -> Option<(Value, usize)> {
    let mut fields = group::Bank::default();
    for row in rows(source)? {
        fields.add(row[1].as_array()?)?;
    }
    let (bank, raw) = fields.finish()?;
    let frame = json!([64, 109, code, bank.len(), hex::encode(raw), bank, BYTES]);
    let size = length(&frame, BYTES + 64)?;
    Some((frame, size))
}

struct Frame<'a>(usize, &'a [u8], bool);

struct Field {
    last: u16,
    slot: u16,
    size: u32,
}

const _: () = assert!(MAX <= u16::MAX as usize);

struct Index {
    pages: Pages,
    unit: usize,
    raw: Vec<u8>,
    fields: Vec<Field>,
    cap: usize,
}

fn id(cell: &[u8]) -> usize {
    match cell {
        [x] => *x as usize,
        [x, y] => u16::from_le_bytes([*x, *y]) as usize,
        _ => unreachable!(),
    }
}

impl Index {
    fn new(code: u16, n: usize, text: &str, cap: usize) -> Option<Self> {
        let k = Kernel::find(|id, _| id == code)?;
        if !(1..=FIELDS).contains(&k.width) {
            return None;
        }
        let count = text.len() / (2 * k.width * unit(n));
        if !(1..=512).contains(&count) {
            return None;
        }
        Self::layout(Pages::One((k, count)), n, text, cap)
    }

    fn layout(pages: Pages, n: usize, text: &str, cap: usize) -> Option<Self> {
        let unit = unit(n);
        let cells: usize = pages.entries().iter().map(|(k, rows)| k.width * rows).sum();
        if !(1..=MAX).contains(&n)
            || !(9..=BYTES).contains(&cap)
            || cells > 32768
            || n > cells
            || text.len() != cells * unit * 2
            || text.as_bytes().iter().any(u8::is_ascii_uppercase)
        {
            return None;
        }
        let raw = hex::decode(text).ok()?;
        let mut fields = Vec::with_capacity(n);
        for (i, cell) in raw.chunks_exact(unit).enumerate() {
            let index = id(cell);
            if index == fields.len() && index < n {
                fields.push(Field {
                    last: i as u16,
                    slot: 0,
                    size: 0,
                });
            } else {
                fields.get_mut(index)?.last = i as u16;
            }
        }
        if fields.len() != n {
            return None;
        }
        Some(Self {
            pages,
            unit,
            raw,
            fields,
            cap,
        })
    }

    fn evaluate(mut self, wire: &[u8], mut take: impl FnMut() -> Option<Value>) -> Option<Vec<u8>> {
        let mut values = Vec::new();
        let mut free = Vec::new();
        let mut keys = keys::Keys::new(wire, self.fields.len());
        let mut ids = [0; FIELDS];
        let multi = matches!(&self.pages, Pages::Group(_));
        let mut out = if multi {
            b"[64,118,[".to_vec()
        } else {
            Vec::with_capacity(7)
        };
        let limit = self.cap - if multi { 2 } else { 0 };
        let mut pos = 0;
        let mut remaining = group::EXPANDED;
        for (part, (k, n)) in self.pages.entries().iter().enumerate() {
            if part > 0 {
                out.reserve_exact(8);
                out.push(b',');
            }
            let begin = out.len();
            if begin + 9 > limit {
                return None;
            }
            let mut batch = Batch::start(limit, out);
            let allowance = remaining.min(BYTES + 5);
            batch.remaining = allowance.checked_sub(7)?;
            let width = k.width;
            let end = pos + width * n;
            for row in self.raw[pos * self.unit..end * self.unit].chunks_exact(width * self.unit) {
                let mut unique = false;
                let mut cost = k.name.len() + 6 + width;
                for (slot, raw) in ids.iter_mut().zip(row.chunks_exact(self.unit)) {
                    *slot = id(raw);
                    let entry = &mut self.fields[*slot];
                    if entry.size == 0 {
                        unique |= (entry.last as usize) < pos + width;
                        let cell = take()?;
                        plain(std::slice::from_ref(&cell))?;
                        entry.size = keys.insert(&cell)?;
                        entry.slot = if let Some(pos) = free.pop() {
                            values[pos as usize] = cell;
                            pos
                        } else {
                            let pos = values.len() as u16;
                            values.push(cell);
                            pos
                        };
                    }
                    cost = cost.checked_add(entry.size as usize)?;
                }
                batch.charge(cost)?;
                batch.indexed(row, unique, || {
                    let mut args = [&Value::Null; FIELDS];
                    for j in 0..width {
                        args[j] = &values[self.fields[ids[j]].slot as usize];
                    }
                    k.preview(&args[..width])
                })?;
                for (j, &slot) in ids[..width].iter().enumerate() {
                    let entry = &self.fields[slot];
                    if entry.last as usize == pos + j {
                        values[entry.slot as usize] = Value::Null;
                        free.push(entry.slot);
                    }
                }
                pos += width;
            }
            remaining -= allowance - batch.remaining;
            out = batch.finish_at(begin)?.0;
        }
        if multi {
            out.reserve_exact(2);
            out.extend_from_slice(b"]]");
        }
        Some(out)
    }
}

struct Input<'a>(Index, &'a [u8]);

impl<'de> DeserializeSeed<'de> for Input<'_> {
    type Value = Vec<u8>;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        d.deserialize_seq(self)
    }
}
impl<'de> Visitor<'de> for Input<'_> {
    type Value = Vec<u8>;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("dictionary")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let result = self
            .0
            .evaluate(self.1, || seq.next_element().ok().flatten())
            .ok_or_else(|| A::Error::custom("cell"))?;
        if seq.next_element::<serde::de::IgnoredAny>()?.is_some() {
            return Err(A::Error::custom("unused"));
        }
        Ok(result)
    }
}
impl<'de> Visitor<'de> for Frame<'_> {
    type Value = Vec<u8>;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("109")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let bad = || A::Error::custom("index");
        if seq.next_element::<u8>()? != Some(64)
            || seq.next_element::<u8>()? != Some(if self.2 { 118 } else { 109 })
        {
            return Err(bad());
        }
        let plan = if self.2 {
            let header = seq.next_element::<String>()?.ok_or_else(bad)?;
            let count = seq.next_element()?.ok_or_else(bad)?;
            let data = seq.next_element::<String>()?.ok_or_else(bad)?;
            Index::layout(group::parse(&header).ok_or_else(bad)?, count, &data, self.0)
        } else {
            let code = seq.next_element()?.ok_or_else(bad)?;
            let count = seq.next_element()?.ok_or_else(bad)?;
            let data = seq.next_element::<String>()?.ok_or_else(bad)?;
            Index::new(code, count, &data, self.0)
        }
        .ok_or_else(bad)?;
        let bytes = seq
            .next_element_seed(Input(plan, self.1))?
            .ok_or_else(bad)?;
        if seq.next_element::<usize>()? != Some(self.0)
            || seq.next_element::<serde::de::IgnoredAny>()?.is_some()
        {
            return Err(bad());
        }
        Ok(bytes)
    }
}

pub(super) fn stream(wire: &[u8]) -> Option<Vec<u8>> {
    if wire.len() > BYTES + 64
        || (wire.starts_with(b"[64,118,") && wire.trim_ascii_end().len() > BYTES)
    {
        return None;
    }
    let body = wire.trim_ascii_end().strip_suffix(b"]")?;
    let last = body.iter().rposition(|&b| b == b',')?;
    let cap = serde_json::from_slice(&body[last + 1..]).ok()?;
    let mut d = serde_json::Deserializer::from_slice(wire);
    let bank = wire
        .splitn(6, |&b| b == b',')
        .nth(5)
        .and_then(|v| v.strip_prefix(b"["))
        .unwrap_or_default();
    let out = d
        .deserialize_seq(Frame(cap, bank, wire.starts_with(b"[64,118,")))
        .ok()?;
    d.end().ok()?;
    Some(out)
}

fn select(source: &Value, limit: usize) -> Option<Value> {
    let (original, columns) = pack(source)?;
    let compact = length(&columns, BYTES + 64)?;
    let indexed = encode(source, &columns[2]);
    let size = indexed.as_ref().map(|(_, size)| *size);
    let spec = json!([columns[2], rows(source)?.len(), original, compact, size]);
    let choice = if limit < original.min(compact).min(size.unwrap_or(usize::MAX)) {
        Value::Null
    } else if size.is_some_and(|n| n < original.min(compact)) {
        indexed?.0
    } else if compact < original {
        columns
    } else {
        json!([71, source])
    };
    Some(Value::Array(vec![
        64.into(),
        110.into(),
        spec,
        choice,
        false.into(),
    ]))
}

pub(super) fn request(args: &[Value]) -> R<Value> {
    let no = (27, 2);
    match args {
        [op, pages, input, output] if op == 119 => group::compile(pages, input, output),
        [op, head, count, text, bank, limit] if op == 118 => {
            length(args, BYTES - 3).ok_or(no)?;
            let pages = group::parse(head.as_str().ok_or(no)?).ok_or(no)?;
            let count = count.as_u64().ok_or(no)? as usize;
            let index = Index::layout(
                pages,
                count,
                text.as_str().ok_or(no)?,
                limit.as_u64().ok_or(no)? as usize,
            )
            .ok_or(no)?;
            run(index, bank, count)
        }
        [op, source, max] if op == 110 => {
            Agent::pack_indexed(source, max.as_u64().ok_or(no)? as usize)
        }
        [op, id, count, text, bank, limit] if op == 109 => {
            length(args, BYTES + 61).ok_or(no)?;
            let count = count.as_u64().ok_or(no)? as usize;
            let index = Index::new(
                id.as_u64().and_then(|n| n.try_into().ok()).ok_or(no)?,
                count,
                text.as_str().ok_or(no)?,
                limit.as_u64().ok_or(no)? as usize,
            )
            .ok_or(no)?;
            run(index, bank, count)
        }
        _ => Err(no),
    }
}

impl Agent {
    pub fn indexed_frame(source: &Value) -> R<Value> {
        let (_, v) = pack(source).ok_or((27, 2))?;
        encode(source, &v[2]).map(|(v, _)| v).ok_or((27, 2))
    }

    pub fn pack_indexed(source: &Value, limit: usize) -> R<Value> {
        select(source, limit).ok_or((27, 2))
    }
}

fn run(index: Index, bank: &Value, count: usize) -> R<Value> {
    let no = (27, 2);
    let mut cells = bank
        .as_array()
        .filter(|v| v.len() == count)
        .ok_or(no)?
        .iter()
        .cloned();
    let bytes = index.evaluate(&[], || cells.next()).ok_or(no)?;
    serde_json::from_slice(&bytes).map_err(|_| no)
}
