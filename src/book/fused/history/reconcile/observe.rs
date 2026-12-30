use super::{R, Records, Revision, Value, join, json};
use crate::book::fused::{history::OUTPUT, post};
use sha2::{Digest, Sha256};
use std::io::{BufRead, Read};

pub const OP: u8 = 155;
pub const MAX_REPORT: usize = 128;

struct Row {
    len: u32,
    hash: Revision,
}

const _: () = assert!(size_of::<Row>() == 36);

pub struct Expected {
    rows: Vec<Row>,
    pin: Revision,
    total: usize,
}

pub struct Probe<'a> {
    expected: &'a Expected,
    digest: Sha256,
    matched: usize,
    verified: usize,
    seen: usize,
    changed: bool,
}

impl Expected {
    pub fn read(
        count: usize,
        pin: Revision,
        image: Revision,
        end: Revision,
        input: &mut impl Read,
    ) -> R<Self> {
        let mut total = 0usize;
        let mut last = [0; 32];
        let (rows, digest, source) = Records::scan(count, input, |i, header| {
            let (after, len, hash) = header.observation();
            total = total
                .checked_add(len)
                .filter(|&n| n <= OUTPUT)
                .ok_or((4, i))?;
            last = after;
            Ok(Row {
                len: len as u32,
                hash,
            })
        })?;
        for (i, (got, want)) in [(digest, pin), (source, image), (last, end)]
            .into_iter()
            .enumerate()
        {
            if got != want {
                return Err((31, i));
            }
        }
        Ok(Self { rows, pin, total })
    }

    pub fn begin(&self) -> Probe<'_> {
        Probe {
            expected: self,
            digest: Sha256::new(),
            matched: 0,
            verified: 0,
            seen: 0,
            changed: false,
        }
    }
}

impl Probe<'_> {
    pub fn push(&mut self, mut bytes: &[u8]) -> R<()> {
        let mut offset = self.seen - self.verified;
        self.seen = self.seen.saturating_add(bytes.len());
        if self.seen > OUTPUT {
            return Err((4, self.matched));
        }
        while !self.changed && !bytes.is_empty() {
            let Some(row) = self.expected.rows.get(self.matched) else {
                break;
            };
            let len = row.len as usize;
            let n = bytes.len().min(len - offset);
            self.digest.update(&bytes[..n]);
            bytes = &bytes[n..];
            if offset + n < len {
                break;
            }
            if Revision::from(self.digest.finalize_reset()) != row.hash {
                self.changed = true;
                break;
            }
            self.matched += 1;
            self.verified += len;
            offset = 0;
        }
        Ok(())
    }

    pub fn finish(self) -> R<Value> {
        if self.seen > OUTPUT {
            return Err((4, self.matched));
        }
        let (status, next) = if self.changed {
            (2, Some(2102))
        } else if self.matched < self.expected.rows.len() {
            (1, Some(2120))
        } else if self.verified < self.seen {
            (3, Some(2102))
        } else {
            (0, None)
        };
        Ok(json!([
            64,
            OP,
            hex::encode(self.expected.pin),
            status,
            self.matched,
            self.verified,
            self.seen,
            self.expected.total,
            next,
            false
        ]))
    }
}

pub fn check(words: &[String], mut input: impl BufRead) -> R<Value> {
    let [count, pin, image, end] = words else {
        return Err((18, 0));
    };
    let expected = Expected::read(
        join::count(count)?,
        post::revision(&json!(pin))?,
        post::revision(&json!(image))?,
        post::revision(&json!(end))?,
        &mut input,
    )?;
    let mut probe = expected.begin();
    loop {
        let bytes = input.fill_buf().map_err(|_| (11, 1))?;
        if bytes.is_empty() {
            return probe.finish();
        }
        let n = bytes.len();
        probe.push(bytes)?;
        input.consume(n);
    }
}
