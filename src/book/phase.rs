use super::{R, Value, json, post};
pub mod batch;
pub mod matrix;
pub(super) mod pack;
mod reduce;
mod residual;
pub mod source;
pub mod sweep;
pub(crate) use pack::wire;
pub use reduce::PhaseBook;
pub(super) use reduce::reduction;
pub use residual::rebind;
pub(super) use residual::residual;
mod render;
pub(super) use render::inspect;

pub(super) fn dispatch(args: &[Value]) -> Option<R<Value>> {
    use batch::{compact, snapshot};
    Some(match args {
        [mode, rev, text, cap] if mode == source::OP => source::inline(rev, text, cap),
        [mode, ..] if mode == matrix::OP => matrix::compile(args),
        [mode, rev, rows, cap] if mode == 127 => batch::compile(rev, rows, cap),
        [mode, rev, rows, cap] if mode == 130 => batch::runs::compile(rev, rows, cap),
        [mode, rev, rows, cap] if mode == 132 => batch::runs::lower(rev, rows, cap),
        [mode, rev, window, cap] if mode == 126 => sweep::compile(rev, window, cap),
        [mode, src, rev, cap] if mode == compact::refresh::OP => {
            compact::refresh::compile(src, rev, cap)
        }
        [op, src, by, cap] if op == compact::patch::OP => compact::patch::compile(src, by, cap),
        [mode, src, cap] if mode == compact::OP => compact::compile(src, cap),
        [mode, parts, cap] if mode == pack::OP => pack::plan(parts, cap),
        [mode, tag, raw, cap] if mode == 124 => residual(tag, raw, cap),
        [mode, tag, raw] if mode == 125 => reduction(tag, raw),
        [mode, rev, mask, spans] if mode == 115 => inspect(rev, mask, spans),
        [mode, rev, mask, spans, cap] if mode == OP => compile(rev, mask, spans, cap),
        [mode, rev, text, reply, cap] if mode == snapshot::OP => {
            snapshot::inline(rev, text, reply, cap)
        }
        _ => return None,
    })
}

const OP: u8 = 112;
pub(super) const HEAD: usize = 35;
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
    fn parse(row: &Value, i: usize) -> R<Self> {
        let (start, step, len, weight) =
            <(u16, i32, u16, u16) as serde::Deserialize>::deserialize(row).map_err(|_| (27, i))?;
        Ok(Self {
            start,
            step,
            len,
            weight,
        })
    }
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
}

pub(super) fn encode(revision: &[u8; 32], mask: &Value, rows: &Value) -> R<Vec<u8>> {
    let mask = mask
        .as_u64()
        .filter(|v| (1..=7).contains(v))
        .ok_or((27, 3))? as u8;
    let rows = rows.as_array().ok_or((27, 4))?;
    if let [code, parts] = rows.as_slice()
        && code == pack::OP
    {
        return pack::frame(parts, revision, mask);
    }
    if !(1..=512).contains(&rows.len()) {
        return Err((4, 4));
    }
    let mut frame = Vec::with_capacity(HEAD + WIDTH * rows.len());
    frame.extend([OP, 1, mask]);
    frame.extend(revision);
    for (i, row) in rows.iter().enumerate() {
        Span::parse(row, i)?.write(&mut frame);
    }
    Ok(frame)
}

pub(super) fn selector(mask: &Value, spans: &Value, out: &mut Vec<u8>) -> R<()> {
    let map = encode(&[0; 32], mask, spans)?;
    compact(&map, out);
    Ok(())
}

pub(super) fn compact(map: &[u8], out: &mut Vec<u8>) {
    out.extend(((map.len() - HEAD + 1) as u16).to_le_bytes());
    out.push(map[2]);
    out.extend(&map[HEAD..]);
}

pub(super) fn restore(selector: &[u8], pin: &[u8; 32], map: &mut Vec<u8>) -> R<()> {
    if !(WIDTH + 1..=MAX_FRAME - HEAD + 1).contains(&selector.len()) {
        return Err((25, 0));
    }
    map.clear();
    map.extend([OP, 1, selector[0]]);
    map.extend(pin);
    map.extend(&selector[1..]);
    Ok(())
}

pub(crate) struct Compiled {
    bytes: Vec<u8>,
    shape: [u16; 2],
    bounds: [u16; 2],
    emit: bool,
}

impl Compiled {
    fn new(bytes: Vec<u8>, pin: &[u8; 32], limit: u64) -> R<Self> {
        let plan = Plan::embedded(&bytes, pin)?;
        Ok(Self {
            shape: [plan.positions as u16, plan.visits as u16],
            bounds: plan.bounds,
            emit: (bytes.len() * 2) as u64 <= limit,
            bytes,
        })
    }
}

impl serde::Serialize for Compiled {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let [positions, visits] = self.shape;
        (
            64u8,
            OP,
            (self.bytes[2], positions, visits, self.bounds),
            self.bytes.len(),
            hex::encode(seal(&self.bytes)),
            self.emit.then(|| hex::encode(&self.bytes)),
            false,
        )
            .serialize(serializer)
    }
}

pub(super) fn compile(rev: &Value, mask: &Value, rows: &Value, limit: &Value) -> R<Value> {
    let revision = post::revision(rev)?;
    let frame = encode(&revision, mask, rows)?;
    let limit = limit.as_u64().ok_or((27, 5))?;
    serde_json::to_value(Compiled::new(frame, &revision, limit)?).map_err(|_| (13, 0))
}

#[cfg(test)]
mod tests;
