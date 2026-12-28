use super::{R, Value, json, post};
use std::collections::BTreeMap;

const OP: u8 = 112;
const HEAD: usize = 35;
const WIDTH: usize = 10;
const LIMIT: usize = 32768;
pub const MAX_FRAME: usize = HEAD + WIDTH * 512;
pub const QUERIES: [&str; 3] = ["phase_counts", "phases", "phase_runs"];

#[derive(Clone, Copy)]
struct Span {
    start: u16,
    step: i32,
    len: u16,
    weight: u16,
}

impl Span {
    fn end(self, i: usize) -> R<u16> {
        if self.len == 0 || self.weight == 0 || (self.len == 1) != (self.step == 0) {
            return Err((27, i));
        }
        let last = i64::from(self.start) + i64::from(self.step) * (i64::from(self.len) - 1);
        u16::try_from(last).map_err(|_| (27, i))
    }
    fn read(frame: &[u8; WIDTH]) -> Self {
        Self {
            start: u16::from_le_bytes([frame[0], frame[1]]),
            step: i32::from_le_bytes([frame[2], frame[3], frame[4], frame[5]]),
            len: u16::from_le_bytes([frame[6], frame[7]]),
            weight: u16::from_le_bytes([frame[8], frame[9]]),
        }
    }
    fn write(self, out: &mut Vec<u8>) {
        out.extend(self.start.to_le_bytes());
        out.extend(self.step.to_le_bytes());
        out.extend(self.len.to_le_bytes());
        out.extend(self.weight.to_le_bytes());
    }
}
pub struct Plan<'a> {
    frame: &'a [u8],
    revision: [u8; 32],
    positions: usize,
    bounds: [u16; 2],
    visits: usize,
}

pub fn seal(frame: &[u8]) -> [u8; 32] {
    post::seal(OP, &[0; 32], frame)
}
impl<'a> Plan<'a> {
    pub fn open(frame: &'a [u8], digest: &[u8; 32]) -> R<Self> {
        Self::decode(frame, Some(digest))
    }
    pub(super) fn embedded(frame: &'a [u8], pin: &[u8; 32]) -> R<Self> {
        let plan = Self::decode(frame, None)?;
        if &plan.revision != pin {
            return Err((19, 0));
        }
        Ok(plan)
    }
    fn decode(frame: &'a [u8], digest: Option<&[u8; 32]>) -> R<Self> {
        if !(HEAD + WIDTH..=MAX_FRAME).contains(&frame.len())
            || !(frame.len() - HEAD).is_multiple_of(WIDTH)
            || frame[..2] != [OP, 1]
            || !(1..=7).contains(&frame[2])
        {
            return Err((27, 0));
        }
        if digest.is_some_and(|tag| seal(frame) != *tag) {
            return Err((31, 0));
        }
        let mut result = Self {
            frame,
            revision: frame[3..HEAD].try_into().map_err(|_| (27, 0))?,
            positions: 0,
            bounds: [u16::MAX, 0],
            visits: 0,
        };
        for (i, row) in frame[HEAD..].as_chunks::<WIDTH>().0.iter().enumerate() {
            let s = Span::read(row);
            let last = s.end(i)?;
            result.positions += usize::from(s.len) * usize::from(s.weight);
            if result.positions > LIMIT {
                return Err((4, i));
            }
            result.visits += usize::from(s.len);
            result.bounds[0] = result.bounds[0].min(s.start.min(last));
            result.bounds[1] = result.bounds[1].max(s.start.max(last));
        }
        Ok(result)
    }
    pub fn shape(&self) -> [usize; 2] {
        [self.positions, self.visits]
    }
    pub fn projected<const N: usize, const COMPACT: bool>(
        &self,
        book: &super::Book<N, COMPACT>,
    ) -> R<Vec<u8>> {
        self.render(0, |id| match book.claim(id as usize).phase {
            1 => Some("offered"),
            2 => Some("cancelled"),
            _ => None,
        })
    }
    pub fn revision(&self) -> [u8; 32] {
        self.revision
    }
    pub fn bounds(&self) -> [u16; 2] {
        self.bounds
    }
    pub fn names(&self) -> impl Iterator<Item = &'static str> {
        let mask = self.frame[2];
        QUERIES
            .into_iter()
            .enumerate()
            .filter_map(move |(i, key)| (mask & (1 << i) != 0).then_some(key))
    }
    pub fn segments(&self) -> impl Iterator<Item = (u16, usize)> + '_ {
        self.frame[HEAD..]
            .as_chunks::<WIDTH>()
            .0
            .iter()
            .flat_map(|row| {
                let s = Span::read(row);
                (0..s.len).map(move |i| {
                    (
                        (i64::from(s.start) + i64::from(i) * i64::from(s.step)) as u16,
                        usize::from(s.weight),
                    )
                })
            })
    }
    pub fn render<'label>(
        &self,
        day: u64,
        mut read: impl FnMut(u16) -> Option<&'label str>,
    ) -> R<Vec<u8>> {
        let mask = self.frame[2];
        let mut labels = Vec::with_capacity(12);
        let mut counts = [0usize; 12];
        let mut codes = String::with_capacity(if mask & 6 != 0 { self.positions } else { 0 });
        let mut groups = 0;
        let mut previous = None;
        for (id, n) in self.segments() {
            let label = read(id);
            let i = match labels.iter().position(|&x| x == label) {
                Some(i) => i,
                None if labels.len() < 12 => {
                    labels.push(label);
                    labels.len() - 1
                }
                _ => return Err((31, 0)),
            };
            counts[i] += n;
            if mask & 6 != 0 {
                groups += usize::from(previous != Some(i));
                previous = Some(i);
                codes.extend(std::iter::repeat_n(char::from(b'A' + i as u8), n));
            }
        }
        let mut out = Vec::new();
        fn emit(out: &mut Vec<u8>, row: Value) -> R<()> {
            serde_json::to_writer(&mut *out, &row).map_err(|_| (11, 0))?;
            out.push(10);
            Ok(())
        }
        if mask & 1 != 0 {
            let totals: BTreeMap<_, _> = labels
                .iter()
                .map(|x| x.unwrap_or("missing"))
                .zip(counts)
                .collect();
            emit(&mut out, json!({"day":day,"counts":totals}))?;
        }
        if mask & 6 != 0 {
            let legend: BTreeMap<_, _> = ('A'..='L').zip(labels).collect();
            let compact = mask & 4 != 0 && 10 + 7 * groups < self.positions;
            if mask & 2 != 0 || !compact {
                let first = out.len();
                emit(&mut out, json!({"day":day,"legend":legend,"codes":codes}))?;
                if mask & 6 == 6 && !compact {
                    out.extend_from_within(first..);
                }
            }
            if compact {
                let mut ends = Vec::with_capacity(groups);
                let mut short = String::with_capacity(groups);
                let mut end = 0;
                for run in codes.as_bytes().chunk_by(|x, y| x == y) {
                    end += run.len();
                    short.push(char::from(run[0]));
                    ends.push(end as u16);
                }
                emit(
                    &mut out,
                    json!({"codes":short,"day":day,"ends":ends,"legend":legend}),
                )?;
            }
        }
        Ok(out)
    }
}

pub(super) fn encode(revision: &[u8; 32], mask: &Value, rows: &Value) -> R<Vec<u8>> {
    let mask = mask
        .as_u64()
        .filter(|v| (1..=7).contains(v))
        .ok_or((27, 3))? as u8;
    let rows = rows.as_array().ok_or((27, 4))?;
    if !(1..=512).contains(&rows.len()) {
        return Err((4, 4));
    }
    let mut frame = Vec::with_capacity(HEAD + WIDTH * rows.len());
    frame.extend([OP, 1, mask]);
    frame.extend(revision);
    for (i, row) in rows.iter().enumerate() {
        let (start, step, len, weight) =
            serde_json::from_value::<(u16, i32, u16, u16)>(row.clone()).map_err(|_| (27, i))?;
        Span {
            start,
            step,
            len,
            weight,
        }
        .write(&mut frame);
    }
    Ok(frame)
}

pub(super) fn compile(rev: &Value, mask: &Value, rows: &Value, limit: &Value) -> R<Value> {
    let revision = post::revision(rev)?;
    let frame = encode(&revision, mask, rows)?;
    let limit = limit.as_u64().ok_or((27, 5))?;
    let digest = seal(&frame);
    let plan = Plan::embedded(&frame, &revision)?;
    Ok(json!([
        64,
        OP,
        [mask, plan.positions, plan.visits, plan.bounds],
        frame.len(),
        hex::encode(digest),
        ((frame.len() * 2) as u64 <= limit).then(|| hex::encode(&frame)),
        false
    ]))
}

#[cfg(test)]
mod tests;
