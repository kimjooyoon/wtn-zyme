use super::{History, Projection, R, Revision, Value, join, json, recovery};
use crate::book::effects::forecast::{Header, MAX_REPLY, RECORD, RECORD_BYTES, executable_digest};
use sha2::{Digest, Sha256};
use std::io::{BufRead, Read};

pub mod observe;
pub mod page;

pub const OP: u8 = 150;
pub const MAX_REPORT: usize = 256;

pub trait Journal: Projection {
    fn begin(&mut self, end: u64);
    fn receipt(&mut self) -> R<Value>;
}

pub(super) trait Sink<P: Projection> {
    fn begin(&mut self, _: &mut P, _: u64) {}
    fn push(&mut self, doc: &mut P, op: u8, seal: &Revision, post: &Sha256, view: &[u8]) -> R<()>;
}

impl<P: Projection> Sink<P> for Vec<u8> {
    fn push(&mut self, _: &mut P, _: u8, _: &Revision, _: &Sha256, view: &[u8]) -> R<()> {
        self.extend_from_slice(view);
        Ok(())
    }
}

pub struct Records {
    rows: Vec<Header>,
    pin: Revision,
    image: Revision,
}

impl Records {
    fn scan<T>(
        n: usize,
        input: &mut impl Read,
        mut map: impl FnMut(usize, Header) -> R<T>,
    ) -> R<(Vec<T>, Revision, Revision)> {
        if !(1..=recovery::MAX).contains(&n) {
            return Err((4, 0));
        }
        let mut hash = Sha256::new();
        let mut rows = Vec::with_capacity(n);
        let mut image = [0; 32];
        let mut buf = [0; RECORD_BYTES];
        for i in 0..n {
            input.read_exact(&mut buf).map_err(|_| (25, i))?;
            if i == 0 {
                image.copy_from_slice(&buf[3..35])
            }
            let row = Header::unpack(&buf, &image).map_err(|(e, _)| (e, i))?;
            rows.push(map(i, row)?);
            hash.update(buf);
        }
        Ok((rows, hash.finalize().into(), image))
    }

    fn parse(n: usize, input: &mut impl Read) -> R<Self> {
        let (rows, pin, image) = Self::scan(n, input, |_, row| Ok(row))?;
        Ok(Self { rows, pin, image })
    }

    pub fn read(n: usize, pin: &Revision, input: &mut impl Read) -> R<Self> {
        let records = Self::parse(n, input)?;
        if &records.pin != pin {
            return Err((31, 0));
        }
        if records.image != executable_digest()? {
            return Err((31, 1));
        }
        Ok(records)
    }
}

pub fn pin(count: &str, mut input: impl BufRead) -> R<Value> {
    let n = join::count(count)?;
    let (_, pin, image) = Records::scan(n, &mut input, |_, _| Ok(()))?;
    if !input.fill_buf().map_err(|_| (11, 0))?.is_empty() {
        return Err((25, n));
    }
    Ok(json!([
        64,
        RECORD,
        n,
        hex::encode(pin),
        hex::encode(image),
        false
    ]))
}

struct Check<'a> {
    records: &'a Records,
    at: usize,
    first: Option<[usize; 2]>,
    mask: u8,
    remaining: usize,
    capture: Option<page::Capture>,
}

impl<'a> Check<'a> {
    fn new(records: &'a Records, remaining: usize, capture: Option<page::Capture>) -> Self {
        Self {
            records,
            at: 0,
            first: None,
            mask: 0,
            remaining,
            capture,
        }
    }
}

impl<P: Journal> Sink<P> for Check<'_> {
    fn begin(&mut self, doc: &mut P, end: u64) {
        doc.begin(end);
    }

    fn push(&mut self, doc: &mut P, op: u8, seal: &Revision, post: &Sha256, view: &[u8]) -> R<()> {
        let row = self.records.rows.get(self.at).ok_or((25, self.at))?;
        let receipt = serde_json::to_vec(&doc.receipt()?).map_err(|_| (13, self.at))?;
        let size = receipt.len() + 1 + view.len();
        self.remaining = self.remaining.checked_sub(size).ok_or((4, self.at))?;
        if size > MAX_REPLY {
            return Err((4, self.at));
        }
        let digest = Sha256::new()
            .chain_update(&receipt)
            .chain_update(b"\n")
            .chain_update(view)
            .finalize()
            .into();
        let mask = row.diff(op, seal, &post.clone().finalize().into(), size, &digest);
        if mask != 0 {
            self.first.get_or_insert([self.at, mask.into()]);
            self.mask |= mask;
        }
        if self.mask == 0
            && let Some(capture) = &mut self.capture
        {
            capture.append(&receipt);
            capture.append(b"\n");
            capture.append(view);
        }
        self.at += 1;
        Ok(())
    }
}

impl History<'_> {
    fn inspect<'a>(
        &self,
        input: impl BufRead,
        size: u64,
        revision: &Revision,
        doc: &mut impl Journal,
        mut check: Check<'a>,
    ) -> R<Check<'a>> {
        if self.pick.is_some() || self.cuts.len() != check.records.rows.len() {
            return Err((25, 0));
        }
        self.walk(input, size, revision, check.remaining, doc, &mut check)?;
        if check.at != self.cuts.len() {
            return Err((25, check.at));
        }
        Ok(check)
    }

    pub fn reconcile(
        &self,
        input: impl BufRead,
        size: u64,
        revision: &Revision,
        view_cap: usize,
        doc: &mut impl Journal,
        records: &Records,
    ) -> R<Vec<u8>> {
        let check = self.inspect(
            input,
            size,
            revision,
            doc,
            Check::new(records, view_cap, None),
        )?;
        let end = self.cuts.last().ok_or((25, 0))?.end;
        let report = json!([
            64,
            OP,
            check.mask == 0,
            check.at,
            check.first,
            check.mask,
            end,
            hex::encode(self.expected),
            hex::encode(records.pin),
            hex::encode(revision),
            false
        ]);
        let mut bytes = serde_json::to_vec(&report).map_err(|_| (13, 0))?;
        bytes.push(10);
        if bytes.len() > MAX_REPORT {
            return Err((4, 0));
        }
        Ok(bytes)
    }
}
