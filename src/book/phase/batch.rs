use super::{PhaseBook, R, Span, Value, json, post, render, sweep};

pub(crate) mod compact;
mod evaluate;
pub mod runs;
#[cfg(test)]
mod tests;

const HEAD: usize = 38;
const WIDTH: usize = 4;
pub const MAX_FRAME: usize = HEAD + WIDTH * sweep::MAX_ROWS;
const OP: u8 = 127;
const SHIFT: u32 = 11;
const _: () = assert!(2 * sweep::MAX_ROWS == 1 << SHIFT);

#[derive(Debug, Clone, Copy)]
enum Storage<'a> {
    Frame(&'a [u8]),
    Packed(runs::Tape<'a>),
}

impl<'a> Storage<'a> {
    fn len(self) -> usize {
        match self {
            Self::Frame(f) => (f.len() - HEAD) / WIDTH,
            Self::Packed(t) => t.count,
        }
    }
    fn ranges(self) -> impl Iterator<Item = (usize, usize)> + Clone + 'a {
        let (frame, tape) = match self {
            Self::Frame(f) => (Some(f), None),
            Self::Packed(t) => (None, Some(t)),
        };
        frame
            .into_iter()
            .flat_map(ranges)
            .chain(tape.into_iter().flat_map(|t| t.ranges()))
    }
}

#[derive(Debug)]
pub struct Batch<'a> {
    storage: Storage<'a>,
    repeat: bool,
    revision: [u8; 32],
    bounds: [u16; 2],
    limit: usize,
    positions: usize,
    cost: Option<[usize; 5]>,
    edges: Vec<u32>,
}

pub fn seal(frame: &[u8]) -> [u8; 32] {
    post::seal(OP, &[0; 32], frame)
}

fn ranges(frame: &[u8]) -> impl ExactSizeIterator<Item = (usize, usize)> + Clone + '_ {
    frame[HEAD..].as_chunks::<WIDTH>().0.iter().map(|r| {
        let word = |i| usize::from(u16::from_le_bytes([r[i], r[i + 1]]));
        (word(0), word(2))
    })
}

fn words(lo: usize, end: usize) -> usize {
    end.div_ceil(64) - lo / 64
}

impl<'a> Batch<'a> {
    pub fn open(frame: &'a [u8], grant: &[u8; 32]) -> R<Self> {
        if !(HEAD + WIDTH..=MAX_FRAME).contains(&frame.len())
            || !(frame.len() - HEAD).is_multiple_of(WIDTH)
            || frame[..2] != [OP, 1]
        {
            return Err((27, 0));
        }
        if seal(frame) != *grant {
            return Err((31, 0));
        }
        Self::parse(frame)
    }

    fn parse(frame: &'a [u8]) -> R<Self> {
        let limit = u32::from_le_bytes(frame[34..HEAD].try_into().unwrap()) as usize;
        Self::build(
            Storage::Frame(frame),
            frame[2..34].try_into().unwrap(),
            limit,
        )
    }

    fn build(storage: Storage<'a>, revision: [u8; 32], limit: usize) -> R<Self> {
        if !(1..=sweep::MAX_REPLY).contains(&limit) {
            return Err((27, 4));
        }
        if let Storage::Packed(t) = storage
            && t.streaming()
        {
            return Ok(t.bounded(revision, limit));
        }
        let n = storage.len();
        let rows = storage.ranges();
        if n > 1 {
            let (lo, len) = rows.clone().next().unwrap();
            if rows.clone().skip(1).all(|pair| pair == (lo, len)) {
                let end = lo + len;
                if !(1..=super::LIMIT).contains(&len) || end > 65536 {
                    return Err((27, 0));
                }
                let read = words(lo, end);
                return Ok(Self {
                    storage,
                    repeat: true,
                    revision,
                    bounds: [lo as u16, (end - 1) as u16],
                    limit,
                    positions: len * n,
                    cost: Some([read * n, read, len * n, len, 1]),
                    edges: Vec::new(),
                });
            }
        }
        let mut edges = Vec::with_capacity(n * 2);
        let mut bounds = [u16::MAX, 0];
        let mut direct = 0;
        let mut positions = 0;
        for (i, (lo, len)) in rows.enumerate() {
            let end = lo + len;
            if !(1..=super::LIMIT).contains(&len) || end > 65536 {
                return Err((27, i));
            }
            direct += words(lo, end);
            positions += len;
            bounds[0] = bounds[0].min(lo as u16);
            bounds[1] = bounds[1].max((end - 1) as u16);
            let code = (i as u32) << 1;
            edges.extend([
                ((lo as u32) << SHIFT) | code,
                ((end as u32) << SHIFT) | code | 1,
            ]);
        }
        edges.sort_unstable();
        let mut plan = Self {
            storage,
            repeat: false,
            revision,
            bounds,
            limit,
            positions,
            cost: None,
            edges,
        };
        plan.cost = Some(plan.measure(direct));
        Ok(plan)
    }

    fn measure(&self, direct: usize) -> [usize; 5] {
        let mut segmented = 0;
        let mut ids = 0;
        let mut segments = 0;
        for (lo, end, _, _) in self.steps() {
            if lo != end {
                segmented += words(lo, end);
                ids += end - lo;
                segments += 1;
            }
        }
        [direct, segmented.min(direct), self.positions, ids, segments]
    }

    fn steps(&self) -> impl Iterator<Item = (usize, usize, usize, bool)> + '_ {
        let (mut live, mut last) = (0usize, 0);
        let compact = match self.storage {
            Storage::Packed(t) if !self.repeat && t.streaming() => Some(t),
            _ => None,
        };
        self.edges
            .iter()
            .copied()
            .chain(compact.into_iter().flat_map(|t| t.edges()))
            .map(move |edge| {
                let end = (edge >> SHIFT) as usize;
                let lo = if live > 0 { last } else { end };
                let close = edge & 1 != 0;
                if close {
                    live -= 1
                } else {
                    live += 1
                }
                last = end;
                (lo, end, (edge as usize >> 1) & (sweep::MAX_ROWS - 1), close)
            })
    }

    pub fn revision(&self) -> [u8; 32] {
        self.revision
    }
    pub fn bounds(&self) -> [u16; 2] {
        self.bounds
    }
    pub fn limit(&self) -> usize {
        self.limit
    }
    pub fn cost(&self) -> [usize; 5] {
        self.cost.unwrap_or_else(|| {
            let direct = self
                .storage
                .ranges()
                .map(|(lo, width)| words(lo, lo + width))
                .sum();
            self.measure(direct)
        })
    }
    pub fn positions(&self) -> usize {
        self.positions
    }
    pub(in crate::book) fn rows(&self) -> usize {
        self.storage.len()
    }

    #[cfg(test)]
    fn frame(&self) -> &[u8] {
        let Storage::Frame(f) = self.storage else {
            panic!()
        };
        f
    }

    fn affine(&self) -> Option<[i32; 4]> {
        let Storage::Frame(frame) = self.storage else {
            return None;
        };
        if frame.len() <= sweep::FRAME {
            return None;
        }
        let mut rows = ranges(frame);
        let n = rows.len();
        let (first, width) = rows.next()?;
        let (second, w) = rows.next()?;
        let step = second as i32 - first as i32;
        if step == 0
            || w != width
            || !rows
                .enumerate()
                .all(|(i, (at, w))| width == w && first as i32 + step * (i as i32 + 2) == at as i32)
        {
            return None;
        }
        Some([first as i32, width as i32, step, n as i32])
    }
}

fn decode(row: &Value, i: usize, used: usize) -> R<(u16, u16, i32, u16)> {
    use serde::Deserialize;
    let (first, width, step, n) = match row.as_array().map(Vec::len) {
        Some(2) => {
            let (a, b) = <(u16, u16)>::deserialize(row).map_err(|_| (27, i))?;
            (a, b, 0, 1)
        }
        Some(4) => <(u16, u16, i32, u16)>::deserialize(row).map_err(|_| (27, i))?,
        _ => return Err((27, i)),
    };
    if n == 0 || (n == 1 && step != 0) || !(1..=super::LIMIT).contains(&usize::from(width)) {
        return Err((27, i));
    }
    if used + usize::from(n) > sweep::MAX_ROWS {
        return Err((4, i));
    }
    let last = i64::from(first) + i64::from(step) * i64::from(n - 1);
    let end = u16::try_from(last).map_err(|_| (27, i))?;
    first.max(end).checked_add(width - 1).ok_or((27, i))?;
    Ok((first, width, step, n))
}

fn expand(out: &mut Vec<u8>, row: &Value, i: usize) -> R<()> {
    let (first, width, step, n) = decode(row, i, (out.len() - HEAD) / WIDTH)?;
    for k in 0..n {
        let at = (i64::from(first) + i64::from(step) * i64::from(k)) as u16;
        out.extend(at.to_le_bytes());
        out.extend(width.to_le_bytes());
    }
    Ok(())
}

pub(in crate::book) fn compile(pin: &Value, input: &Value, cap: &Value) -> R<Value> {
    request(pin, input, cap, false)
}

fn request(pin: &Value, input: &Value, cap: &Value, compact: bool) -> R<Value> {
    let (rev, rows, limit) = preflight(pin, input, cap)?;
    let chosen = lower(rev, rows, Some(limit))?;
    Ok(match chosen {
        Selection::Slide(bytes, s, spec, cost) => sweep::reply(&json!(spec), &bytes, &s, cost),
        Selection::Union(bytes, tag, bounds, cost) => {
            let n = (bytes.len() - HEAD) / WIDTH;
            let (bytes, tag) = if let Some(encoded) = compact.then(|| runs::pack(&bytes)).flatten()
            {
                let tag = runs::seal(&encoded);
                (encoded, tag)
            } else {
                (bytes, tag)
            };
            runs::quote(&bytes, tag, n, bounds, cost, limit)
        }
    })
}

fn preflight<'a>(pin: &Value, input: &'a Value, cap: &Value) -> R<([u8; 32], &'a [Value], u32)> {
    let rev = post::revision(pin)?;
    let rows = validate(input)?;
    let limit = cap
        .as_u64()
        .filter(|n| (1..=sweep::MAX_REPLY as u64).contains(n))
        .ok_or((27, 4))?;
    Ok((rev, rows, limit as u32))
}

pub(in crate::book) const ROW_BYTES: usize = 384;
const _: () = assert!(ROW_BYTES * sweep::MAX_ROWS <= sweep::MAX_REPLY);
enum Selection {
    Slide(Vec<u8>, sweep::Sweep, [i32; 4], [usize; 5]),
    Union(Vec<u8>, [u8; 32], [u16; 2], [usize; 5]),
}

pub(in crate::book) struct Projection {
    pub frame: Vec<u8>,
    pub shape: [usize; 2],
    pub info: [u16; 4],
}

pub(in crate::book) fn poststate(rev: [u8; 32], input: &Value) -> R<Projection> {
    let (frame, shape, rows, [lo, hi]) = match lower(rev, validate(input)?, None)? {
        Selection::Slide(bytes, s, _, cost) => (
            bytes,
            [s.positions(), s.lookups(cost)],
            s.rows(),
            s.bounds(),
        ),
        Selection::Union(bytes, _, bounds, cost) => {
            let n = (bytes.len() - HEAD) / WIDTH;
            (bytes, [cost[2], cost[3]], n, bounds)
        }
    };
    Ok(Projection {
        info: [u16::from(frame[0]), rows as u16, lo, hi],
        frame,
        shape,
    })
}

fn validate(input: &Value) -> R<&[Value]> {
    let rows = input.as_array().ok_or((27, 3))?;
    if !(1..=sweep::MAX_ROWS).contains(&rows.len()) {
        return Err((4, 3));
    }
    Ok(rows)
}

fn lower(rev: [u8; 32], rows: &[Value], limit: Option<u32>) -> R<Selection> {
    let mut frame = Vec::with_capacity(HEAD + rows.len() * WIDTH);
    frame.extend([OP, 1]);
    frame.extend(rev);
    frame.extend([0; 4]);
    for (i, row) in rows.iter().enumerate() {
        expand(&mut frame, row, i)?;
    }
    let limit = limit.unwrap_or_else(|| (((frame.len() - HEAD) / WIDTH) * ROW_BYTES) as u32);
    frame[HEAD - 4..HEAD].copy_from_slice(&limit.to_le_bytes());
    let tag = seal(&frame);
    let plan = Batch::parse(&frame)?;
    let priced = plan.cost();
    if let Some(choice) = slide(rev, plan.affine(), limit, priced)? {
        return Ok(choice);
    }
    let bounds = plan.bounds;
    Ok(Selection::Union(frame, tag, bounds, priced))
}

fn slide(
    rev: [u8; 32],
    spec: Option<[i32; 4]>,
    limit: u32,
    priced: [usize; 5],
) -> R<Option<Selection>> {
    if let Some(spec) = spec {
        let [a, w, d, n] = spec;
        let (bytes, s) = sweep::encode(rev, (a as u16, w as u16, d, n as u16), limit)?;
        let cost = s.cost();
        if cost[1] <= priced[1] && s.lookups(cost) == priced[3] {
            return Ok(Some(Selection::Slide(bytes, s, spec, cost)));
        }
    }
    Ok(None)
}
