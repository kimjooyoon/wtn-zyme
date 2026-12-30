use super::{
    History, OUTPUT, Projection, R, Revision, Value, WIRE, events, join, json, phase, post,
    reconcile::{Journal, Sink},
    snapshot, windows,
};
use crate::book::effects::forecast::{
    Header, MAX_BEFORE, MAX_ROWS, RECORD_BYTES, executable_digest, prefix_rows,
};
use sha2::{Digest, Sha256};
use std::io::Read;

pub const OP: u8 = 152;
pub mod order;

pub struct Sequence {
    grant: Revision,
    data: String,
    frame: Vec<u8>,
    count: usize,
}

struct Plan<'a> {
    history: History<'a>,
    verbs: u64,
    rows: usize,
}

fn number(s: &str, min: usize, max: usize) -> R<usize> {
    s.parse::<usize>()
        .ok()
        .filter(|n| (min..=max).contains(n) && s == n.to_string())
        .ok_or((18, 0))
}

impl Sequence {
    pub fn read(count: &str, grant: &str, bytes: &str, mut input: impl Read) -> R<Self> {
        let count = join::count(count)?;
        let grant = post::revision(&json!(grant))?;
        let bytes = number(bytes, 1, MAX_BEFORE)?;
        let mut data = String::with_capacity(bytes);
        input
            .by_ref()
            .take(bytes as u64)
            .read_to_string(&mut data)
            .map_err(|_| (11, 0))?;
        if data.len() != bytes {
            return Err((25, 0));
        }
        let mut frame = Vec::new();
        input
            .take(WIRE as u64 + 1)
            .read_to_end(&mut frame)
            .map_err(|_| (11, 1))?;
        Ok(Self {
            grant,
            data,
            frame,
            count,
        })
    }

    fn plan(&self) -> R<Plan<'_>> {
        let history = History::open(&self.frame, &self.grant)?;
        if history.cuts.len() != self.count
            || history.cuts[self.count - 1].end != self.data.len() as u64
        {
            return Err((25, self.count));
        }
        let mut at = history.cuts[0].start as usize;
        let prefix = prefix_rows(self.data.get(..at).ok_or((25, 0))?)?;
        let (mut verbs, mut rows) = (0, 0);
        for (i, cut) in history.cuts.iter().enumerate() {
            if cut.start != at as u64 {
                return Err((25, i));
            }
            let (n, bits) = events::inspect(&self.data.as_bytes()[at..cut.end as usize])?;
            rows += n;
            if prefix + rows > MAX_ROWS {
                return Err((4, i));
            }
            verbs |= bits;
            at = cut.end as usize;
        }
        Ok(Plan {
            history,
            verbs,
            rows,
        })
    }

    pub fn data(&self) -> &str {
        &self.data
    }

    fn shape(&self) -> R<(Plan<'_>, Revision)> {
        let plan = self.plan()?;
        let head = Sha256::digest(self.data.as_bytes()).into();
        plan.history.walk(
            self.data.as_bytes(),
            self.data.len() as u64,
            &head,
            OUTPUT,
            &mut Shape,
            &mut Vec::new(),
        )?;
        Ok((plan, head))
    }

    pub fn quote(&self) -> R<Value> {
        let (
            Plan {
                history,
                verbs,
                rows,
            },
            head,
        ) = self.shape()?;
        Ok(json!([
            64,
            OP,
            self.count,
            hex::encode(self.grant),
            hex::encode(head),
            self.data.len(),
            verbs,
            rows,
            history.mask | 8,
            history.bounds[0],
            history.bounds[1],
            history.positions,
            self.count * RECORD_BYTES,
            false
        ]))
    }

    pub fn forecast(&self, end: &str, limits: &[String], doc: &mut impl Journal) -> R<Vec<u8>> {
        self.verify(end, limits, doc).map(|(_, records)| records)
    }

    fn verify(
        &self,
        end: &str,
        limits: &[String],
        doc: &mut impl Journal,
    ) -> R<(History<'_>, Vec<u8>)> {
        let [cap, verbs, rows, reads, lo, hi, positions] = limits else {
            return Err((27, 2));
        };
        let end = post::revision(&json!(end))?;
        let limit = number(cap, 1, OUTPUT)?;
        let verbs = number(verbs, 1, (1 << 19) - 1)? as u64;
        let rows = number(rows, 1, MAX_ROWS)?;
        let reads = number(reads, 9, 15)? as u8;
        let lo = number(lo, 0, u16::MAX as usize)? as u16;
        let hi = number(hi, lo as usize, u16::MAX as usize)? as u16;
        let positions = number(positions, 1, phase::sweep::MAX_READS)?;
        let p = self.plan()?;
        let h = p.history;
        if h.mask & !reads != 0
            || h.bounds[0] < lo
            || h.bounds[1] > hi
            || h.positions > positions
            || p.rows > rows
            || p.verbs & !verbs != 0
        {
            return Err((18, 0));
        }
        let mut batch = Batch {
            image: executable_digest()?,
            remaining: limit,
            out: Vec::with_capacity(self.count * RECORD_BYTES),
        };
        h.walk(
            self.data.as_bytes(),
            self.data.len() as u64,
            &end,
            limit,
            doc,
            &mut batch,
        )?;
        if batch.out.len() != self.count * RECORD_BYTES {
            return Err((25, self.count));
        }
        Ok((h, batch.out))
    }
}

struct Shape;
impl Projection for Shape {
    fn apply(&mut self, _: u64, _: &str) -> R<()> {
        Ok(())
    }
    fn project(&mut self, _: &phase::Plan<'_>) -> R<Vec<u8>> {
        Ok(Vec::new())
    }
    fn snapshot(&mut self, _: &snapshot::View<'_>, _: bool) -> R<Vec<u8>> {
        Ok(Vec::new())
    }
    fn matrix(&mut self, _: &phase::matrix::Matrix<'_>, _: bool) -> R<Vec<u8>> {
        Ok(Vec::new())
    }
    fn windows(&mut self, _: &windows::View<'_>, _: bool) -> R<Vec<u8>> {
        Ok(Vec::new())
    }
}

struct Batch {
    image: Revision,
    remaining: usize,
    out: Vec<u8>,
}

impl<P: Journal> Sink<P> for Batch {
    fn begin(&mut self, doc: &mut P, end: u64) {
        doc.begin(end);
    }
    fn push(&mut self, doc: &mut P, op: u8, seal: &Revision, post: &Sha256, view: &[u8]) -> R<()> {
        let at = self.out.len() / RECORD_BYTES;
        let ack = serde_json::to_vec(&doc.receipt()?).map_err(|_| (13, at))?;
        let row = Header::predict(
            op,
            seal,
            post.clone().finalize().into(),
            &ack,
            view,
            self.remaining,
        )
        .map_err(|(e, _)| (e, at))?;
        self.remaining = self.remaining.checked_sub(row.len()).ok_or((4, at))?;
        self.out.extend_from_slice(&row.pack(self.image));
        Ok(())
    }
}
