use super::*;
use crate::book::fused::{history::resume, matrix};

pub const OP: u8 = 154;

pub struct Order<'a> {
    history: History<'a>,
    records: Vec<u8>,
    data: &'a [u8],
    before: Revision,
}

pub enum Query<'a> {
    Plan(phase::Plan<'a>),
    Snapshot(snapshot::View<'a>),
    Matrix(phase::matrix::Matrix<'a>),
    Windows(windows::View<'a>),
}

pub struct Step<'a> {
    pub start: u64,
    pub before: Revision,
    pub statements: &'a str,
    pub query: Query<'a>,
    record: &'a [u8; RECORD_BYTES],
}

impl Step<'_> {
    pub fn matches(&self, next: &Revision, reply: &[u8]) -> bool {
        self.record[67..99] == *next
            && self.record[99..103] == (reply.len() as u32).to_le_bytes()
            && &self.record[103..] == Sha256::digest(reply).as_slice()
    }
}

struct Binding {
    tag: Revision,
    writes: Revision,
    before: Revision,
    start: usize,
}

impl Sequence {
    fn binding(&self, start: usize, pin: &Revision) -> Binding {
        let (prefix, writes) = self.data.as_bytes().split_at(start);
        let before = Sha256::digest(prefix).into();
        let writes = Sha256::digest(writes).into();
        let tag = Sha256::new()
            .chain_update([64, OP, 1])
            .chain_update((self.count as u16).to_le_bytes())
            .chain_update(self.grant)
            .chain_update((start as u32).to_le_bytes())
            .chain_update(before)
            .chain_update(writes)
            .chain_update(Sha256::digest(&self.frame))
            .chain_update(pin)
            .finalize()
            .into();
        Binding {
            tag,
            writes,
            before,
            start,
        }
    }

    pub fn order_quote(&self, records: &str) -> R<Value> {
        let pin = post::revision(&json!(records))?;
        let (p, _) = self.shape()?;
        let b = self.binding(p.history.cuts[0].start as usize, &pin);
        Ok(json!([
            64,
            OP,
            hex::encode(b.tag),
            hex::encode(b.writes),
            hex::encode(b.before),
            b.start,
            self.data.len() - b.start,
            self.count,
            false
        ]))
    }

    pub fn order(
        &self,
        tag: &Revision,
        writes: &Revision,
        end: &str,
        limits: &[String],
        doc: &mut impl Journal,
    ) -> R<Order<'_>> {
        let (history, records) = self.verify(end, limits, doc)?;
        let b = self.binding(
            history.cuts[0].start as usize,
            &Sha256::digest(&records).into(),
        );
        if *tag != b.tag || *writes != b.writes {
            return Err((18, 0));
        }
        Ok(Order {
            history,
            records,
            before: b.before,
            data: self.data.as_bytes(),
        })
    }
}

impl Order<'_> {
    pub fn execute(self, mut submit: impl FnMut(Step<'_>) -> R<()>) -> R<()> {
        let mut before = self.before;
        let mut map = Vec::new();
        let (records, tail) = self.records.as_chunks::<RECORD_BYTES>();
        if !tail.is_empty() || records.len() != self.history.cuts.len() {
            return Err((25, 0));
        }
        for (i, (cut, record)) in self.history.cuts.iter().zip(records).enumerate() {
            let after = record[67..99].try_into().unwrap();
            let statements = &self.data[cut.start as usize..cut.end as usize];
            let mut run = |map: &mut Vec<u8>| {
                let query = if let Some((_, view)) = resume::packed(cut.map, &before)? {
                    Query::Windows(view)
                } else {
                    match resume::restore(cut.map, &before, map)? {
                        snapshot::OP => Query::Snapshot(snapshot::View::open(map, &before)?),
                        matrix::OP => Query::Matrix(phase::matrix::Matrix::embedded(map, after)?),
                        windows::OP => Query::Windows(windows::View::open(map, &before)?),
                        events::OP => Query::Plan(phase::Plan::embedded(map, &before)?),
                        _ => return Err((27, i)),
                    }
                };
                submit(Step {
                    start: cut.start,
                    before,
                    statements: std::str::from_utf8(statements).map_err(|_| (25, i))?,
                    query,
                    record,
                })
            };
            if let Err(err) = run(&mut map) {
                return Err(if i == 0 && err.0 != 21 { err } else { (21, i) });
            }
            before = after;
        }
        Ok(())
    }
}
