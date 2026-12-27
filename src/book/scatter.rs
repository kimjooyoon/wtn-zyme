use super::{
    MAX_EVENTS, R, Value,
    cycle::{WIDTH, decode_key, encode_key, valid_key},
    held, json, post,
};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const TAG: u8 = 103;
const HEADER: usize = PREFIX + 32;
pub const PREFIX: usize = 5;
pub const KEYS: usize = 256;
pub const MAX_BYTES: usize = HEADER + WIDTH * KEYS + MAX_EVENTS;
pub type Query = (u16, Option<u16>);

pub struct Map<'a> {
    revision: &'a [u8; 32],
    keys: &'a [[u8; WIDTH]],
    slots: &'a [u8],
}

fn dimensions([_, _, lo, hi, last]: [u8; PREFIX]) -> (usize, usize) {
    (
        usize::from(u16::from_le_bytes([lo, hi])) + 1,
        usize::from(last) + 1,
    )
}

pub fn extent(prefix: [u8; PREFIX]) -> usize {
    let (count, width) = dimensions(prefix);
    HEADER + width * WIDTH + count
}

impl<'a> Map<'a> {
    pub fn open(frame: &'a [u8], expected: &[u8; 32]) -> R<Self> {
        if !(HEADER..=MAX_BYTES).contains(&frame.len()) {
            return Err((4, 0));
        }
        if &seal(frame) != expected {
            return Err((31, 0));
        }
        Self::parse(frame)
    }

    pub(super) fn parse(frame: &'a [u8]) -> R<Self> {
        let Some((prefix @ [TAG, 1, ..], body)) = frame.split_first_chunk::<PREFIX>() else {
            return Err((9, 0));
        };
        let (count, width) = dimensions(*prefix);
        if width > count || frame.len() != extent(*prefix) {
            return Err((25, 0));
        }
        let (revision, body) = body.split_first_chunk::<32>().ok_or((25, 0))?;
        let (raw, slots) = body.split_at(WIDTH * width);
        let (keys, _) = raw.as_chunks::<WIDTH>();
        let mut sorted = [[0u8; WIDTH]; KEYS];
        for (i, key) in keys.iter().enumerate() {
            if !valid_key(key) {
                return Err((27, i));
            }
            sorted[i] = *key;
        }
        sorted[..width].sort_unstable();
        if sorted[..width].windows(2).any(|pair| pair[0] == pair[1]) {
            return Err((27, 0));
        }
        let mut used = 0;
        for (i, &slot) in slots.iter().enumerate() {
            let slot = usize::from(slot);
            if slot > used || slot >= width {
                return Err((27, i));
            }
            used += usize::from(slot == used);
        }
        if used != width {
            return Err((27, count));
        }
        Ok(Self {
            revision,
            keys,
            slots,
        })
    }

    pub fn revision(&self) -> &[u8; 32] {
        self.revision
    }
    pub fn keys(&self) -> impl ExactSizeIterator<Item = Query> + Clone + '_ {
        self.keys.iter().copied().map(decode_key)
    }
    pub fn slots(&self) -> &'a [u8] {
        self.slots
    }
    pub fn queries(&self) -> impl ExactSizeIterator<Item = Query> + Clone + '_ {
        self.slots
            .iter()
            .map(|&i| decode_key(self.keys[usize::from(i)]))
    }
}

pub fn seal(frame: &[u8]) -> [u8; 32] {
    Sha256::new()
        .chain_update(b"zyme.balance.103\0")
        .chain_update(frame)
        .finalize()
        .into()
}

pub fn encode(revision: &[u8; 32], queries: impl ExactSizeIterator<Item = R<Query>>) -> R<Vec<u8>> {
    let n = queries.len();
    if !(1..=MAX_EVENTS).contains(&n) {
        return Err((4, 3));
    }
    let mut keys = BTreeMap::new();
    let start = HEADER + WIDTH * n.min(KEYS);
    let mut frame = Vec::with_capacity(start + n);
    let [lo, hi] = ((n - 1) as u16).to_le_bytes();
    frame.extend([TAG, 1, lo, hi, 0]);
    frame.extend(revision);
    frame.resize(start, 0);
    for (i, q) in queries.enumerate() {
        if i == n {
            return Err((25, i));
        }
        let key = q?;
        let next = keys.len();
        let slot = match keys.entry(key) {
            std::collections::btree_map::Entry::Occupied(e) => *e.get(),
            std::collections::btree_map::Entry::Vacant(e) => {
                let slot = u8::try_from(next).map_err(|_| (4, i))?;
                let at = HEADER + WIDTH * next;
                frame[at..at + WIDTH].copy_from_slice(&encode_key(key));
                *e.insert(slot)
            }
        };
        frame.push(slot);
    }
    if frame.len() != start + n {
        return Err((25, frame.len() - start));
    }
    frame[4] = (keys.len() - 1) as u8;
    let head = HEADER + WIDTH * keys.len();
    if head < start {
        frame.copy_within(start.., head);
        frame.truncate(head + n);
    }
    Ok(frame)
}

pub(super) fn compile(rev: &Value, rows: &Value, limit: &Value) -> R<Value> {
    let revision = post::revision(rev)?;
    let rows = rows.as_array().ok_or((27, 3))?;
    let limit = limit.as_u64().ok_or((27, 4))?;
    let frame = encode(
        &revision,
        rows.iter().enumerate().map(|(i, v)| held::query(v, i)),
    )?;
    let bytes = frame.len();
    let wire = ((bytes * 2) as u64 <= limit).then(|| hex::encode(&frame));
    Ok(json!([
        64,
        TAG,
        rows.len(),
        usize::from(frame[4]) + 1,
        bytes,
        hex::encode(seal(&frame)),
        wire,
        false
    ]))
}

#[cfg(test)]
mod tests;
