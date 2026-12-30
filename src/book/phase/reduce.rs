use super::{HEAD, MAX_FRAME, Plan, R, Span, Value, WIDTH, json, post, render};
use crate::book::{Book, Event, Receipt};

mod ranges;

type Word = [u64; 2];
type Block = [Word; 16];

#[derive(Default)]
pub struct PhaseBook {
    book: Book<64, true>,
    blocks: Vec<Option<Box<Block>>>,
}

impl PhaseBook {
    pub(super) fn label(&self, id: u16) -> Option<&'static str> {
        match self.book.claim(usize::from(id)).phase {
            1 => Some("offered"),
            2 => Some("cancelled"),
            _ => None,
        }
    }
    pub fn accepts(&self, e: Event) -> bool {
        post::valid(e) && self.book.accepts(e)
    }

    pub fn apply(&mut self, event @ [op, _, key, _]: Event) -> R<Receipt> {
        if !post::valid(event) {
            return Err((27, self.book.len()));
        }
        let row = self.book.apply(event)?;
        if row[0] == 1 && matches!(op, 5 | 6) {
            let id = key as usize;
            let block = id / 1024;
            if self.blocks.len() <= block {
                self.blocks.resize_with(block + 1, || None);
            }
            let words = self.blocks[block].get_or_insert_with(Default::default);
            let [offered, cancelled] = &mut words[id / 64 % 16];
            let bit = 1 << (id % 64);
            if op == 5 {
                *offered |= bit;
            } else {
                *offered &= !bit;
                *cancelled |= bit;
            }
        }
        Ok(row)
    }

    pub(super) fn word(&self, n: usize) -> Word {
        self.blocks
            .get(n / 16)
            .and_then(Option::as_deref)
            .map_or([0; 2], |block| block[n % 16])
    }

    pub(super) fn sum(&self, row: Span) -> [usize; 2] {
        let mut totals = [0; 2];
        let mut visit = |n: usize, mask: u64| {
            let [a, b] = self.word(n);
            totals[0] += (a & mask).count_ones() as usize;
            totals[1] += (b & mask).count_ones() as usize;
        };
        if let Some([lo, hi]) = window(row) {
            let first = lo / 64;
            let last = hi / 64;
            for n in first..=last {
                let left = if n == first { lo % 64 } else { 0 };
                let right = if n == last { 63 - hi % 64 } else { 0 };
                visit(n, (u64::MAX << left) & (u64::MAX >> right));
            }
        } else {
            for i in 0..row.len {
                let id = (i32::from(row.start) + i32::from(i) * row.step) as usize;
                visit(id / 64, 1 << (id % 64));
            }
        }
        totals.map(|v| v * usize::from(row.weight))
    }
}

fn window(s: Span) -> Option<[usize; 2]> {
    let start = usize::from(s.start);
    let delta = usize::from(s.len) - 1;
    match s.step {
        -1 => Some([start - delta, start]),
        0 | 1 => Some([start, start + delta]),
        _ => None,
    }
}

impl Plan<'_> {
    fn spans(&self) -> impl Iterator<Item = Span> + '_ {
        self.frame[HEAD..]
            .as_chunks::<WIDTH>()
            .0
            .iter()
            .map(Span::read)
    }

    pub fn reduction(&self) -> [usize; 2] {
        if self.frame[2] != 1 {
            return [0, self.visits];
        }
        let mut cost = [0; 2];
        for row in self.spans() {
            if let Some([lo, hi]) = window(row) {
                cost[0] += hi / 64 + 1 - lo / 64;
            } else {
                cost[1] += usize::from(row.len);
            }
        }
        cost
    }

    pub fn indexed(&self, state: &PhaseBook) -> R<Vec<u8>> {
        if self.frame[2] != 1 {
            return self.projected(&state.book);
        }
        let (mut offered, mut cancelled) = (0, 0);
        for row in self.spans() {
            let [a, b] = state.sum(row);
            offered += a;
            cancelled += b;
        }
        let missing = self
            .positions
            .checked_sub(offered + cancelled)
            .ok_or((31, 0))?;
        render::counts(missing, offered, cancelled)
    }
}

pub(in crate::book) fn reduction(tag: &Value, raw: &Value) -> R<Value> {
    let digest = post::revision(tag)?;
    let n = raw
        .as_str()
        .map(str::len)
        .filter(|n| *n <= MAX_FRAME * 2)
        .ok_or((27, 3))?;
    let text = crate::gatereview::input::hex(raw, n).ok_or((27, 3))?;
    let bytes = hex::decode(text).map_err(|_| (27, 3))?;
    let p = Plan::open(&bytes, &digest)?;
    Ok(json!([
        64,
        125,
        [bytes[2], p.shape(), p.bounds(), hex::encode(p.revision())],
        p.reduction(),
        false
    ]))
}

#[cfg(test)]
mod tests;
