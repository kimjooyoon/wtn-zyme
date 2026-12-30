use super::{Check, History, Journal, R, Records, Revision, Value, join, json};
use crate::book::fused::{history::OUTPUT, post};
use sha2::{Digest, Sha256};
use std::{io::BufRead, ops::Range};

pub const OP: u8 = 153;

pub struct Page {
    records: Records,
    token: Revision,
    from: usize,
    limit: usize,
}

struct Slice {
    token: Revision,
    span: Range<usize>,
    first: [usize; 2],
    last: usize,
    total: usize,
}

fn number(s: &str, min: usize) -> R<usize> {
    s.parse::<usize>()
        .ok()
        .filter(|&v| (min..=OUTPUT).contains(&v) && v.to_string() == s)
        .ok_or((18, 0))
}

fn locate(
    records: &Records,
    key: &Revision,
    head: &Revision,
    from: usize,
    limit: usize,
) -> R<Slice> {
    let mut total = 0usize;
    let end = from.checked_add(limit).ok_or((4, 0))?;
    let mut first = None;
    let mut last = 0;
    for (i, row) in records.rows.iter().enumerate() {
        let at = total;
        total = total
            .checked_add(row.len())
            .filter(|&v| v <= OUTPUT)
            .ok_or((4, i))?;
        if at <= from && from < total {
            first = Some([i, from - at]);
        }
        if at < end {
            last = i;
        }
    }
    let first = first.ok_or((4, 0))?;
    let token = Sha256::new()
        .chain_update([64, OP, 1])
        .chain_update(records.pin)
        .chain_update(key)
        .chain_update(head)
        .chain_update((from as u32).to_le_bytes())
        .chain_update((limit as u32).to_le_bytes())
        .finalize()
        .into();
    Ok(Slice {
        token,
        span: from..end.min(total),
        first,
        last,
        total,
    })
}

pub fn quote(words: &[String], mut input: impl BufRead) -> R<Value> {
    let [n, pin, key, head, from, limit] = words else {
        return Err((27, 2));
    };
    let n = join::count(n)?;
    let pin = post::revision(&json!(pin))?;
    let key = post::revision(&json!(key))?;
    let head = post::revision(&json!(head))?;
    let from = number(from, 0)?;
    let limit = number(limit, 1)?;
    let records = Records::parse(n, &mut input)?;
    if !input.fill_buf().map_err(|_| (11, 0))?.is_empty() {
        return Err((25, n));
    }
    if records.pin != pin {
        return Err((31, 0));
    }
    let slice = locate(&records, &key, &head, from, limit)?;
    let end = slice.span.end;
    Ok(json!([
        64,
        OP,
        hex::encode(slice.token),
        from,
        end,
        slice.first,
        slice.last,
        slice.total,
        (end < slice.total).then_some(end),
        false
    ]))
}

impl Page {
    pub fn new(records: Records, token: Revision, from: &str, limit: &str) -> R<Self> {
        Ok(Self {
            records,
            token,
            from: number(from, 0)?,
            limit: number(limit, 1)?,
        })
    }
}

pub(super) struct Capture {
    range: Range<usize>,
    offset: usize,
    bytes: Vec<u8>,
}

impl Capture {
    pub(super) fn append(&mut self, part: &[u8]) {
        let begin = self.range.start.saturating_sub(self.offset);
        let end = self.range.end.saturating_sub(self.offset).min(part.len());
        if begin < end {
            self.bytes.extend_from_slice(&part[begin..end]);
        }
        self.offset += part.len();
    }
}

impl History<'_> {
    pub fn replies(
        &self,
        input: impl BufRead,
        size: u64,
        head: &Revision,
        cap: usize,
        doc: &mut impl Journal,
        page: &Page,
    ) -> R<Vec<u8>> {
        let slice = locate(&page.records, &self.expected, head, page.from, page.limit)?;
        if page.token != slice.token {
            return Err((31, 2));
        }
        if slice.total > cap || cap > OUTPUT {
            return Err((4, 0));
        }
        let capture = Capture {
            bytes: Vec::with_capacity(slice.span.len()),
            range: slice.span,
            offset: 0,
        };
        let check = self.inspect(
            input,
            size,
            head,
            doc,
            Check::new(&page.records, cap, Some(capture)),
        )?;
        if let Some([index, _]) = check.first {
            return Err((31, index));
        }
        let saved = check.capture.ok_or((25, 0))?;
        if saved.offset != slice.total || saved.bytes.len() != saved.range.len() {
            return Err((25, 0));
        }
        Ok(saved.bytes)
    }
}
