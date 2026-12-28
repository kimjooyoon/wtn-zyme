use super::{PhaseBook, R, Span, Value, json, post, render};
use std::collections::BTreeMap;
mod window;

pub const FRAME: usize = 48;
pub const MAX_ROWS: usize = 1024;
pub const MAX_REPLY: usize = 1 << 20;
pub const MAX_READS: usize = MAX_ROWS * super::LIMIT;
const OP: u8 = 126;

#[derive(Debug)]
pub struct Sweep {
    revision: [u8; 32],
    first: u16,
    width: u16,
    step: i32,
    rows: u16,
    limit: u32,
    bounds: [u16; 2],
}

#[derive(Clone, Copy)]
struct Slice(usize, usize);

impl Slice {
    fn words(self) -> usize {
        (self.0 + self.1 - 1) / 64 + 1 - self.0 / 64
    }
    fn count(self, book: &PhaseBook) -> [usize; 2] {
        book.sum(Span {
            start: self.0 as u16,
            step: i32::from(self.1 > 1),
            len: self.1 as u16,
            weight: 1,
        })
    }
}

enum Read {
    Full(Slice),
    Shift(Slice, Slice),
}

pub fn seal(bytes: &[u8]) -> [u8; 32] {
    post::seal(OP, &[0; 32], bytes)
}

impl Sweep {
    pub fn open(bytes: &[u8], approved: &[u8; 32]) -> R<Self> {
        if bytes.len() != FRAME || bytes[..2] != [OP, 1] {
            return Err((27, 0));
        }
        if seal(bytes) != *approved {
            return Err((31, 0));
        }
        let short = |i| u16::from_le_bytes([bytes[i], bytes[i + 1]]);
        let first = short(34);
        let width = short(36);
        let step = i32::from_le_bytes(bytes[38..42].try_into().unwrap());
        let rows = short(42);
        let limit = u32::from_le_bytes(bytes[44..].try_into().unwrap());
        if !(1..=MAX_ROWS).contains(&(rows as usize))
            || !(1..=super::LIMIT).contains(&(width as usize))
            || (rows == 1) != (step == 0)
            || !(1..=MAX_REPLY).contains(&(limit as usize))
        {
            return Err((27, 3));
        }
        let last = i64::from(first) + i64::from(step) * i64::from(rows - 1);
        let last = u16::try_from(last).map_err(|_| (27, 3))?;
        let high = first.max(last).checked_add(width - 1).ok_or((27, 3))?;
        Ok(Self {
            revision: bytes[2..34].try_into().unwrap(),
            first,
            width,
            step,
            rows,
            limit,
            bounds: [first.min(last), high],
        })
    }

    pub fn revision(&self) -> [u8; 32] {
        self.revision
    }
    pub fn bounds(&self) -> [u16; 2] {
        self.bounds
    }
    pub fn positions(&self) -> usize {
        usize::from(self.width) * usize::from(self.rows)
    }
    pub fn limit(&self) -> usize {
        self.limit as usize
    }
    pub(in crate::book) fn rows(&self) -> usize {
        self.rows as usize
    }
    pub(in crate::book) fn lookups(&self, [_, _, _, visits, shifts]: [usize; 5]) -> usize {
        visits - shifts * self.step.unsigned_abs() as usize
    }

    fn reads(&self) -> impl Iterator<Item = Read> + '_ {
        let width = usize::from(self.width);
        let d = self.step.unsigned_abs() as usize;
        (0..self.rows).map(move |i| {
            let start = (i64::from(self.first) + i64::from(i) * i64::from(self.step)) as usize;
            let full = Slice(start, width);
            if i > 0 && 2 * d < width {
                let (leave, enter) = if self.step > 0 {
                    (Slice(start - d, d), Slice(start + width - d, d))
                } else {
                    (Slice(start + width, d), Slice(start, d))
                };
                if leave.words() + enter.words() < full.words() {
                    return Read::Shift(leave, enter);
                }
            }
            Read::Full(full)
        })
    }

    pub fn cost(&self) -> [usize; 5] {
        let mut c = [0, 0, self.positions(), 0, 0];
        for (i, op) in self.reads().enumerate() {
            let start = (i64::from(self.first) + i as i64 * i64::from(self.step)) as usize;
            c[0] += Slice(start, usize::from(self.width)).words();
            let (words, ids) = match op {
                Read::Full(r) => (r.words(), r.1),
                Read::Shift(a, b) => {
                    c[4] += 1;
                    (a.words() + b.words(), a.1 + b.1)
                }
            };
            c[1] += words;
            c[3] += ids;
        }
        c
    }

    fn collect(&self, mut append: impl FnMut(Read, &mut Vec<u8>) -> R<()>) -> R<Vec<u8>> {
        let mut out = Vec::with_capacity((usize::from(self.rows) * 80).min(self.limit()));
        for (i, op) in self.reads().enumerate() {
            append(op, &mut out)?;
            if out.len() > self.limit() {
                return Err((4, i));
            }
        }
        Ok(out)
    }

    pub fn indexed(&self, book: &PhaseBook) -> R<Vec<u8>> {
        let mut totals = [0usize; 2];
        self.collect(|op, out| {
            match op {
                Read::Full(full) => totals = full.count(book),
                Read::Shift(a, b) => {
                    let (left, right) = (a.count(book), b.count(book));
                    for i in 0..2 {
                        totals[i] = totals[i].checked_sub(left[i]).ok_or((31, i))? + right[i];
                    }
                }
            }
            let [offered, cancelled] = totals;
            let missing = usize::from(self.width)
                .checked_sub(offered + cancelled)
                .ok_or((31, 0))?;
            render::append_counts(out, missing, offered, cancelled)
        })
    }

    pub fn render(
        &self,
        day: u64,
        mut label: impl FnMut(u16) -> Option<&'static str>,
    ) -> R<Vec<u8>> {
        let mut counts = BTreeMap::new();
        self.collect(|op, out| {
            let added = match op {
                Read::Full(range) => {
                    counts.clear();
                    range
                }
                Read::Shift(a, b) => {
                    for i in a.0..a.0 + a.1 {
                        let key = label(i as u16).unwrap_or("missing");
                        let count: &mut usize = counts.get_mut(key).ok_or((31, i))?;
                        *count = count.checked_sub(1).ok_or((31, i))?;
                        if *count == 0 {
                            counts.remove(key);
                        }
                    }
                    b
                }
            };
            for i in added.0..added.0 + added.1 {
                *counts
                    .entry(label(i as u16).unwrap_or("missing"))
                    .or_default() += 1;
            }
            out.extend(b"{\"counts\":");
            serde_json::to_writer(&mut *out, &counts).map_err(|_| (11, 0))?;
            out.extend(b",\"day\":");
            serde_json::to_writer(&mut *out, &day).map_err(|_| (11, 0))?;
            out.extend(b"}\n");
            Ok(())
        })
    }
}

pub(in crate::book) fn compile(pin: &Value, spec: &Value, cap: &Value) -> R<Value> {
    let rev = post::revision(pin)?;
    let (first, width, step, rows) =
        <(u16, u16, i32, u16) as serde::Deserialize>::deserialize(spec).map_err(|_| (27, 3))?;
    let limit = cap
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .ok_or((27, 4))?;
    let (bytes, s) = encode(rev, (first, width, step, rows), limit)?;
    Ok(reply(spec, &bytes, &s, s.cost()))
}

pub(super) fn encode(
    rev: [u8; 32],
    (first, width, step, rows): (u16, u16, i32, u16),
    limit: u32,
) -> R<(Vec<u8>, Sweep)> {
    let mut bytes = Vec::with_capacity(FRAME);
    bytes.extend([OP, 1]);
    bytes.extend(rev);
    bytes.extend(first.to_le_bytes());
    bytes.extend(width.to_le_bytes());
    bytes.extend(step.to_le_bytes());
    bytes.extend(rows.to_le_bytes());
    bytes.extend(limit.to_le_bytes());
    let tag = seal(&bytes);
    let s = Sweep::open(&bytes, &tag)?;
    Ok((bytes, s))
}

pub(super) fn reply(spec: &Value, bytes: &[u8], s: &Sweep, cost: [usize; 5]) -> Value {
    json!([
        64,
        OP,
        [spec, s.bounds(), cost, s.limit()],
        FRAME,
        hex::encode(seal(bytes)),
        hex::encode(bytes),
        false
    ])
}

#[cfg(test)]
mod tests;
