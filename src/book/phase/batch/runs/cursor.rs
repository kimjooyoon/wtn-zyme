use super::super::{SHIFT, Storage};
pub(in crate::book) mod lower;
use super::{Batch, HEAD, MAX_FRAME, OP, R, REPEAT, WIDTH, seal, sweep, value};

const LANES: usize = 16;
const BITS: u32 = LANES.ilog2();
const END: u32 = u32::MAX;
const _: () = assert!(LANES.is_power_of_two() && BITS + SHIFT + 17 <= 32);

#[derive(Clone, Copy, Debug)]
struct Run {
    first: i32,
    step: i32,
    width: u16,
    n: u16,
}

impl Run {
    fn read(data: &mut &[u8]) -> Option<Self> {
        let (row, rest) = data.split_at_checked(4)?;
        let first = i32::from(value(row));
        let code = value(&row[2..]);
        let width = (code & !REPEAT) + 1;
        *data = rest;
        let (step, n) = if code & REPEAT != 0 {
            let (tail, rest) = data.split_at_checked(4)?;
            *data = rest;
            (
                i32::from(i16::from_le_bytes([tail[0], tail[1]])),
                value(&tail[2..]),
            )
        } else {
            (0, 1)
        };
        Some(Self {
            first,
            step,
            width,
            n,
        })
    }
    fn last(self) -> i32 {
        self.first + (i32::from(self.n) - 1) * self.step
    }
}

#[derive(Debug, Clone, Copy)]
pub(in crate::book) struct Tape<'a> {
    tokens: &'a [u8],
    limit: u32,
    pub(in crate::book::phase::batch) count: usize,
    groups: usize,
}

impl<'a> Tape<'a> {
    pub(in crate::book) fn parse(body: &'a [u8]) -> R<Self> {
        if body.len() < 12 || body.len() >= MAX_FRAME - 34 || !body.len().is_multiple_of(4) {
            return Err((27, 0));
        }
        Self::decode(
            &body[4..],
            Some(u32::from_le_bytes(body[..4].try_into().unwrap())),
        )
    }
    pub(in crate::book) fn program(tokens: &'a [u8]) -> R<Self> {
        if tokens.is_empty()
            || tokens.len() > MAX_FRAME - HEAD
            || !tokens.len().is_multiple_of(WIDTH)
        {
            return Err((27, 0));
        }
        Self::decode(tokens, None)
    }
    fn decode(tokens: &'a [u8], limit: Option<u32>) -> R<Self> {
        let mut data = tokens;
        let (mut count, mut groups) = (0, 0);
        let mut last: Option<Run> = None;
        let mut delta = None;
        let mut canonical = true;
        while !data.is_empty() {
            let start = data;
            let r = Run::read(&mut data).ok_or((25, count))?;
            if start.len() - data.len() == 8 && r.n < 3 {
                return Err((27, count));
            }
            if usize::from(r.n) > sweep::MAX_ROWS - count {
                return Err((4, count));
            }
            let high = r.first.max(r.last());
            if r.last() < 0 || high + i32::from(r.width) > 65536 {
                return Err((27, count));
            }
            let mut next = None;
            if let Some(prev) = last.filter(|p| p.width == r.width) {
                let difference = r.first - prev.last();
                if prev.n > 1 {
                    canonical &= prev.step != difference;
                } else {
                    canonical &= delta != Some(difference) && (r.n == 1 || r.step != difference);
                    if r.n == 1 {
                        next = Some(difference);
                    }
                }
            }
            delta = next;
            last = Some(r);
            groups += 1;
            count += usize::from(r.n);
        }
        if !canonical || (limit.is_some() && count * WIDTH <= tokens.len()) {
            return Err((27, count));
        }
        Ok(Self {
            tokens,
            limit: limit.unwrap_or((count * super::super::ROW_BYTES) as u32),
            count,
            groups,
        })
    }
    fn blocks(self) -> impl Iterator<Item = Run> + Clone + 'a {
        let mut bytes = self.tokens;
        std::iter::from_fn(move || Run::read(&mut bytes))
    }
    pub(super) fn spans(self) -> impl Iterator<Item = (i32, u16, i32, u16)> + 'a {
        self.blocks().map(|r| (r.first, r.width, r.step, r.n))
    }
    pub(in crate::book::phase::batch) fn ranges(
        self,
    ) -> impl Iterator<Item = (usize, usize)> + Clone + 'a {
        self.blocks().flat_map(|r| {
            (0..r.n).map(move |i| {
                (
                    (r.first + i32::from(i) * r.step) as usize,
                    usize::from(r.width),
                )
            })
        })
    }
    pub(in crate::book::phase::batch) fn streaming(self) -> bool {
        self.groups <= LANES / 2
    }
    pub(in crate::book::phase::batch) fn fold_cheaper(self, span_words: usize) -> bool {
        let mut distinct = 0;
        let mut minimum = 0;
        for r in self.blocks() {
            let rows = usize::from(r.n);
            distinct += if r.step == 0 { 1 } else { rows };
            minimum += rows * usize::from(r.width).div_ceil(64);
        }
        span_words + 2 * distinct - 2 < minimum
    }
    pub(in crate::book::phase::batch) fn bounded(
        self,
        revision: [u8; 32],
        limit: usize,
    ) -> Batch<'a> {
        let mut bounds = [u16::MAX, 0];
        let mut positions = 0;
        let mut repeat = false;
        for r in self.blocks() {
            bounds[0] = bounds[0].min(r.first.min(r.last()) as u16);
            bounds[1] = bounds[1].max((r.first.max(r.last()) + i32::from(r.width) - 1) as u16);
            positions += usize::from(r.n) * usize::from(r.width);
            repeat = self.groups == 1 && r.step == 0;
        }
        let cost = repeat.then(|| {
            let [lo, hi] = bounds.map(usize::from);
            let read = super::super::words(lo, hi + 1);
            [read * self.count, read, positions, hi + 1 - lo, 1]
        });
        Batch {
            storage: Storage::Packed(self),
            repeat,
            revision,
            bounds,
            positions,
            limit,
            cost,
            edges: Vec::new(),
        }
    }
    pub(in crate::book::phase::batch) fn edges(self) -> impl Iterator<Item = u32> {
        assert!(self.streaming());
        let mut heads = [END; LANES];
        let mut strides = [0u32; LANES];
        let mut left = [0u16; LANES];
        let mut offset = 0;
        for (j, r) in self.blocks().enumerate() {
            let first = r.first.min(r.last()) as u32;
            let mut index = offset;
            let width = u32::from(r.width);
            let mut stride = r.step.unsigned_abs() << SHIFT;
            if r.step < 0 {
                index += u32::from(r.n) - 1;
                stride -= 2;
            } else {
                stride += 2;
            }
            for end in 0..2 {
                let lane = 2 * j + end;
                let at = first + width * end as u32;
                let edge = (at << SHIFT) | (index << 1) | end as u32;
                heads[lane] = (edge << BITS) | lane as u32;
                strides[lane] = stride << BITS;
                left[lane] = r.n;
            }
            offset += u32::from(r.n);
        }
        std::iter::from_fn(move || {
            let key = *heads.iter().min()?;
            if key == END {
                return None;
            }
            let lane = key as usize & (LANES - 1);
            left[lane] -= 1;
            heads[lane] = if left[lane] == 0 {
                END
            } else {
                key + strides[lane]
            };
            Some(key >> BITS)
        })
    }
    pub(in crate::book) fn batch(self, pin: [u8; 32]) -> R<Batch<'a>> {
        Batch::build(Storage::Packed(self), pin, self.limit as usize)
    }
    pub(in crate::book) fn original(self, pin: &[u8; 32], mut write: impl FnMut(&[u8])) {
        write(&[super::super::OP, 1]);
        write(pin);
        write(&self.limit.to_le_bytes());
        let mut chunk = [0; 64];
        let mut used = 0;
        for (lo, width) in self.ranges() {
            chunk[used..used + 2].copy_from_slice(&(lo as u16).to_le_bytes());
            chunk[used + 2..used + 4].copy_from_slice(&(width as u16).to_le_bytes());
            used += 4;
            if used == chunk.len() {
                write(&chunk);
                used = 0;
            }
        }
        if used > 0 {
            write(&chunk[..used]);
        }
    }
    pub(in crate::book) fn size(self) -> u16 {
        (HEAD + self.count * WIDTH) as u16
    }
    pub(in crate::book) fn matches(self, body: &[u8]) -> bool {
        body.len() == 4 + self.count * WIDTH
            && body[..4] == self.limit.to_le_bytes()
            && self.ranges().eq(body[4..]
                .as_chunks::<WIDTH>()
                .0
                .iter()
                .map(|r| (usize::from(value(r)), usize::from(value(&r[2..])))))
    }
}

pub fn direct<'a>(frame: &'a [u8], grant: &[u8; 32]) -> R<Batch<'a>> {
    if !(HEAD + 8..MAX_FRAME).contains(&frame.len()) || frame[..2] != [OP, 1] {
        return Err((27, 0));
    }
    if seal(frame) != *grant {
        return Err((31, 0));
    }
    Tape::parse(&frame[34..])?.batch(frame[2..34].try_into().unwrap())
}
