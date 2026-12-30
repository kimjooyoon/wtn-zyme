use super::{PhaseBook, Plan, R, Span, Word, render};

const PAGE: usize = 1024;
const MIN: usize = 128;

fn band([offered, cancelled]: Word, bit: usize, reverse: bool) -> (u16, usize) {
    let first = 1u64 << bit;
    let (key, same) = if offered & first != 0 {
        (1, offered)
    } else if cancelled & first != 0 {
        (2, cancelled)
    } else {
        (0, !(offered | cancelled))
    };
    let n = if reverse {
        (same << (63 - bit)).leading_ones()
    } else {
        (same >> bit).trailing_ones()
    };
    (key, n as usize)
}

impl PhaseBook {
    fn vacant(&self, id: usize, n: usize, reverse: bool) -> usize {
        let page = id / PAGE;
        if reverse {
            let stop = (id + 1 - n) / PAGE;
            let mut p = page.min(self.blocks.len());
            while p > stop && self.blocks[p - 1].is_none() {
                p -= 1;
            }
            n.min(id + 1 - p * PAGE)
        } else {
            let end = (id + n).div_ceil(PAGE).min(self.blocks.len());
            let mut p = page + 1;
            while p < end && self.blocks[p].is_none() {
                p += 1;
            }
            if p >= self.blocks.len() {
                n
            } else {
                n.min(p * PAGE - id)
            }
        }
    }

    fn ranges(&self, span: Span) -> impl Iterator<Item = (u16, usize)> + '_ {
        let mut i = 0;
        let reverse = span.step < 0;
        let adjacent = matches!(span.step, -1 | 1);
        std::iter::from_fn(move || {
            if i == span.len {
                return None;
            }
            let id = span.id(i) as usize;
            let n = if adjacent {
                usize::from(span.len - i)
            } else {
                1
            };
            let (key, len) = if let Some(Some(block)) = self.blocks.get(id / PAGE) {
                let (key, size) = band(block[id / 64 % 16], id % 64, reverse);
                (key, n.min(size))
            } else {
                (0, self.vacant(id, n, reverse))
            };
            i += len as u16;
            Some((key, len * usize::from(span.weight)))
        })
    }
}

impl Plan<'_> {
    pub fn indexed_run_count(&self, state: &PhaseBook) -> Option<usize> {
        if self.frame[2] == 1 || self.visits < MIN {
            return None;
        }
        let limit = self.visits / 2;
        let mut count = 0;
        for span in self.spans() {
            if !matches!(span.step, -1 | 1) {
                count += usize::from(span.len);
            } else {
                let reverse = span.step < 0;
                let mut rank = 0;
                while rank < span.len {
                    let id = usize::from(span.id(rank));
                    let left = usize::from(span.len - rank);
                    count += 1;
                    let width = if let Some(Some(page)) = state.blocks.get(id / PAGE) {
                        let [a, b] = page[id / 64 % 16];
                        let flips = (a ^ (a >> 1)) | (b ^ (b >> 1));
                        let bit = id % 64;
                        let width = left.min(if reverse { bit + 1 } else { 64 - bit });
                        let shift = if reverse { bit + 1 - width } else { bit };
                        let mask = (1u64 << (width - 1)) - 1;
                        count += ((flips >> shift) & mask).count_ones() as usize;
                        width
                    } else {
                        state.vacant(id, left, reverse)
                    };
                    if count > limit {
                        return None;
                    }
                    rank += width as u16;
                }
            }
            if count > limit {
                return None;
            }
        }
        Some(count)
    }

    pub fn indexed_ranges(&self, state: &PhaseBook) -> R<Vec<u8>> {
        if self.indexed_run_count(state).is_none() {
            return self.indexed(state);
        }
        render::emit(
            self.frame[2],
            self.shape(),
            self.spans().flat_map(|row| state.ranges(row)),
            0,
            |k| [None, Some("offered"), Some("cancelled")][usize::from(k)],
        )
    }
}

#[cfg(test)]
mod tests;
