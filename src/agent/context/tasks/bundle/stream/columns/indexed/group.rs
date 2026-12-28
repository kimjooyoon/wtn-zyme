use super::*;
use sha2::{Digest, Sha256};

pub(super) const EXPANDED: usize = 1 << 20;
const PAGE_LIMIT: usize = 16;
const ROW_LIMIT: usize = 4096;

#[derive(Default)]
pub(super) struct Bank<'a> {
    slots: Vec<&'a Value>,
    ids: Vec<u16>,
    positions: HashMap<Vec<u8>, u16>,
}
impl<'a> Bank<'a> {
    pub(super) fn add(&mut self, values: &'a [Value]) -> Option<()> {
        if self.ids.len() + values.len() > 32768 {
            return None;
        }
        for value in values {
            let bytes = serde_json::to_vec(value).ok()?;
            let index = *self.positions.entry(bytes).or_insert_with(|| {
                let i = self.slots.len();
                self.slots.push(value);
                i as u16
            });
            if index as usize >= MAX {
                return None;
            }
            self.ids.push(index);
        }
        Some(())
    }
    pub(super) fn finish(self) -> Option<(Vec<&'a Value>, Vec<u8>)> {
        if self.slots.is_empty() {
            return None;
        }
        let raw = if unit(self.slots.len()) == 1 {
            self.ids.into_iter().map(|id| id as u8).collect()
        } else {
            self.ids.into_iter().flat_map(u16::to_le_bytes).collect()
        };
        Some((self.slots, raw))
    }
}

pub(super) fn parse(header: &str) -> Option<Pages> {
    if !(16..=8 * PAGE_LIMIT).contains(&header.len())
        || !header.len().is_multiple_of(8)
        || header.as_bytes().iter().any(u8::is_ascii_uppercase)
    {
        return None;
    }
    let raw = hex::decode(header).ok()?;
    let mut table = Vec::with_capacity(raw.len() / 4);
    let mut left = ROW_LIMIT;
    for &[a, b, c, d] in raw.as_chunks::<4>().0 {
        let k = Kernel::find(|code, _| code == u16::from_le_bytes([a, b]))?;
        let n = usize::from(u16::from_le_bytes([c, d]));
        if !(1..=512).contains(&n) || !(1..=FIELDS).contains(&k.width) {
            return None;
        }
        left = left.checked_sub(n)?;
        table.push((k, n));
    }
    Some(Pages::Group(table))
}

fn build(pages: &[Value]) -> Option<(Vec<u8>, Vec<u8>)> {
    if !(2..=PAGE_LIMIT).contains(&pages.len()) {
        return None;
    }
    let mut bank = Bank::default();
    let mut header = Vec::with_capacity(pages.len() * 4);
    let mut expected = b"[64,118,[".to_vec();
    let mut left = EXPANDED;
    let mut count = ROW_LIMIT;
    for (i, page) in pages.iter().enumerate() {
        let entries = rows(page)?;
        count = count.checked_sub(entries.len())?;
        left = left.checked_sub(length(page, BYTES)? + 5)?;
        let k = Kernel::find(|_, name| entries[0][0] == name)?;
        header.extend_from_slice(&k.code.to_le_bytes());
        header.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        for row in entries {
            let [op, args] = row.as_array()?.as_slice() else {
                return None;
            };
            let args = args.as_array()?;
            if op != k.name || args.len() != k.width || k.width == 0 || k.width > FIELDS {
                return None;
            }
            plain(args)?;
            bank.add(args)?;
        }
        let old = serde_json::to_vec(&(71, page)).ok()?;
        let reply = Agent::stream_bundle(&old)?;
        if i != 0 {
            expected.push(b',');
        }
        if expected.len() + reply.len() + 2 > BYTES {
            return None;
        }
        expected.extend_from_slice(&reply);
    }
    expected.extend_from_slice(b"]]");
    let (slots, raw) = bank.finish()?;
    let frame = serde_json::to_vec(&(
        64,
        118,
        hex::encode(header),
        slots.len(),
        hex::encode(raw),
        slots,
        expected.len(),
    ))
    .ok()?;
    if frame.len() > BYTES || Agent::stream_columns(&frame)? != expected {
        return None;
    }
    Some((frame, expected))
}

impl Agent {
    pub fn compile_preview_group(pages: &[Value]) -> R<(Vec<u8>, Vec<u8>)> {
        build(pages).ok_or((27, 2))
    }
}

pub(super) fn compile(source: &Value, input: &Value, output: &Value) -> R<Value> {
    let limit = |v: &Value, i| {
        v.as_u64()
            .filter(|n| *n <= BYTES as u64)
            .map(|n| n as usize)
            .ok_or((27, i))
    };
    let a = limit(input, 3)?;
    let b = limit(output, 4)?;
    let pages = source.as_array().ok_or((27, 2))?;
    let (frame, reply) = Agent::compile_preview_group(pages)?;
    let digest = |s: &[u8]| hex::encode(Sha256::digest(s));
    let program = if frame.len() <= a && reply.len() <= b {
        serde_json::from_slice::<Value>(&frame).map_err(|_| (31, 2))?
    } else {
        Value::Null
    };
    Ok(Value::Array(vec![
        64.into(),
        119.into(),
        json!([pages.len(), frame.len(), reply.len()]),
        json!([digest(&frame), digest(&reply)]),
        program,
        false.into(),
    ]))
}
