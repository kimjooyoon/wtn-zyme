use super::{Agent, BYTES, Batch, FIELDS, Kernel, R, Value, json, length, pack, plain, rows};
use serde::{
    Deserializer,
    de::{DeserializeSeed, Error, SeqAccess, Visitor},
};
use std::{
    collections::{HashMap, HashSet},
    fmt,
};

const MAX: usize = 512 * FIELDS;

fn encode(source: &Value, code: &Value) -> Option<(Value, usize)> {
    let mut bank = vec![];
    let mut indices = Vec::new();
    let mut dict = HashMap::new();
    for row in rows(source)? {
        for value in row[1].as_array()? {
            let bytes = serde_json::to_vec(value).ok()?;
            let id = *dict.entry(bytes).or_insert_with(|| {
                let pos = bank.len();
                bank.push(value);
                pos as u16
            });
            indices.push(id);
        }
    }
    if bank.is_empty() {
        return None;
    }
    let raw: Vec<u8> = if bank.len() <= 256 {
        indices.into_iter().map(|n| n as u8).collect()
    } else {
        indices.into_iter().flat_map(u16::to_le_bytes).collect()
    };
    let frame = json!([64, 109, code, bank.len(), hex::encode(raw), bank, BYTES]);
    let size = length(&frame, BYTES + 64)?;
    Some((frame, size))
}

struct Frame(usize);

struct Index {
    k: Kernel,
    n: usize,
    unit: usize,
    raw: Vec<u8>,
    last: Vec<usize>,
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
        let unit = if n <= 256 { 1 } else { 2 };
        let width = k.width * unit;
        if !(1..=FIELDS).contains(&k.width)
            || !(1..=MAX).contains(&n)
            || !(9..=BYTES).contains(&cap)
            || text.is_empty()
            || !text.len().is_multiple_of(2 * width)
            || text.len() > 512 * 2 * width
            || n > text.len() / (2 * unit)
            || text.as_bytes().iter().any(u8::is_ascii_uppercase)
        {
            return None;
        }
        let raw = hex::decode(text).ok()?;
        let mut last = Vec::with_capacity(n);
        for (i, cell) in raw.chunks_exact(unit).enumerate() {
            let index = id(cell);
            if index == last.len() && index < n {
                last.push(i);
            } else {
                *last.get_mut(index)? = i;
            }
        }
        if last.len() != n {
            return None;
        }
        Some(Self {
            k,
            n,
            unit,
            raw,
            last,
            cap,
        })
    }

    fn evaluate(&self, mut take: impl FnMut() -> Option<Value>) -> Option<Vec<u8>> {
        let mut cells: Vec<(usize, Value)> = Vec::with_capacity(self.n);
        let mut keys = HashSet::with_capacity(self.n);
        let mut batch = Batch::new(self.cap);
        let width = self.k.width;
        let mut ids = [0; FIELDS];
        for (i, row) in self.raw.chunks_exact(width * self.unit).enumerate() {
            let mut cost = self.k.name.len() + 6 + width;
            for (slot, raw) in ids.iter_mut().zip(row.chunks_exact(self.unit)) {
                *slot = id(raw);
                if *slot == cells.len() {
                    let cell = take()?;
                    plain(std::slice::from_ref(&cell))?;
                    let key = serde_json::to_vec(&cell).ok()?;
                    let len = key.len();
                    if !keys.insert(key) {
                        return None;
                    }
                    cells.push((len, cell));
                }
                cost = cost.checked_add(cells[*slot].0)?;
            }
            batch.charge(cost)?;
            batch.key.clear();
            batch.key.extend_from_slice(row);
            batch.emit(|| {
                let mut args = [&Value::Null; FIELDS];
                for j in 0..width {
                    args[j] = &cells[ids[j]].1;
                }
                self.k.apply(&args[..width])
            })?;
            for (j, &slot) in ids[..width].iter().enumerate() {
                if self.last[slot] == i * width + j {
                    cells[slot].1 = Value::Null;
                }
            }
        }
        Some(batch.finish()?.0)
    }
}

impl<'de> DeserializeSeed<'de> for Index {
    type Value = Vec<u8>;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        d.deserialize_seq(self)
    }
}
impl<'de> Visitor<'de> for Index {
    type Value = Vec<u8>;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("dictionary")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let result = self
            .evaluate(|| seq.next_element().ok().flatten())
            .ok_or_else(|| A::Error::custom("cell"))?;
        if seq.next_element::<serde::de::IgnoredAny>()?.is_some() {
            return Err(A::Error::custom("unused"));
        }
        Ok(result)
    }
}
impl<'de> Visitor<'de> for Frame {
    type Value = Vec<u8>;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("109")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let bad = || A::Error::custom("index");
        if seq.next_element::<u8>()? != Some(64) || seq.next_element::<u8>()? != Some(109) {
            return Err(bad());
        }
        let code = seq.next_element()?.ok_or_else(bad)?;
        let count = seq.next_element()?.ok_or_else(bad)?;
        let data = seq.next_element::<String>()?.ok_or_else(bad)?;
        let plan = Index::new(code, count, &data, self.0).ok_or_else(bad)?;
        let bytes = seq.next_element_seed(plan)?.ok_or_else(bad)?;
        if seq.next_element::<usize>()? != Some(self.0)
            || seq.next_element::<serde::de::IgnoredAny>()?.is_some()
        {
            return Err(bad());
        }
        Ok(bytes)
    }
}

pub(super) fn stream(wire: &[u8]) -> Option<Vec<u8>> {
    if wire.len() > BYTES + 64 {
        return None;
    }
    let body = wire.trim_ascii_end().strip_suffix(b"]")?;
    let last = body.iter().rposition(|&b| b == b',')?;
    let cap = serde_json::from_slice(&body[last + 1..]).ok()?;
    let mut d = serde_json::Deserializer::from_slice(wire);
    let out = d.deserialize_seq(Frame(cap)).ok()?;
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
            let mut cells = bank
                .as_array()
                .filter(|v| v.len() == count)
                .ok_or(no)?
                .iter()
                .cloned();
            let bytes = index.evaluate(|| cells.next()).ok_or(no)?;
            serde_json::from_slice(&bytes).map_err(|_| no)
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
