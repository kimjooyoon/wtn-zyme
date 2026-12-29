use super::{MAX, Matrix, Seq, window};

pub(super) const SHORT: usize = 16;
pub(super) const MEDIUM: usize = 64;
type Edge = [u16; 4];
type Work = [usize; 6];

fn endpoint(d: usize, residue: usize, k: usize, slot: usize) -> Edge {
    [d as u16, residue as u16, k as u16, slot as u16]
}

fn sweep(edges: &[Edge], mut visit: impl FnMut(Option<Seq>, usize, bool, bool)) {
    let (mut last, mut active) = (0, 0usize);
    let mut group = (0, 0);
    for &[d, r, k, slot] in edges {
        let reset = group != (d, r);
        debug_assert!(!reset || active == 0);
        group = (d, r);
        let k = usize::from(k);
        let span = if active != 0 && k > last {
            Some(Seq {
                start: last * usize::from(d) + usize::from(r),
                step: usize::from(d),
                n: k - last,
            })
        } else {
            None
        };
        let close = slot & 1 == 1;
        visit(span, usize::from(slot / 2), close, reset);
        if close {
            active -= 1
        } else {
            active += 1
        }
        last = k;
    }
    debug_assert_eq!(active, 0);
}

impl Matrix<'_> {
    pub(super) fn schedule<'s>(&self, storage: &'s mut [Edge]) -> (&'s [Edge], Work) {
        let edges = &mut storage[..2 * self.rows.len()];
        let mut costs = [self.base.n, self.logical, 0, 0, 0, 0];
        for (i, row) in self.rows.iter().enumerate() {
            let w = window(row);
            let (r, k) = (w.start % w.step, w.start / w.step);
            edges[2 * i] = endpoint(w.step, r, k, 2 * i);
            edges[2 * i + 1] = endpoint(w.step, r, k + w.n, 2 * i + 1);
            costs[2] += w.n;
            costs[4] += self.base.project(w).words();
        }
        edges.sort_unstable();
        sweep(edges, |span, _, _, _| {
            if let Some(seq) = span {
                costs[3] += seq.n;
                costs[5] += self.base.project(seq).words();
            }
        });
        (edges, costs)
    }
    #[inline(never)]
    fn price<const N: usize>(&self) -> Work {
        self.schedule(&mut [[0; 4]; N]).1
    }
    pub fn prices(&self) -> Work {
        if self.rows.len() <= SHORT {
            self.price::<{ 2 * SHORT }>()
        } else if self.rows.len() <= MEDIUM {
            self.price::<{ 2 * MEDIUM }>()
        } else {
            self.price::<{ 2 * MAX }>()
        }
    }

    pub(super) fn fill<const C: usize>(
        &self,
        table: &mut [[u16; C]],
        edges: &mut [Edge],
        indexed: bool,
        mut add: impl FnMut(Seq, &mut [u16; C]),
    ) {
        let (edges, costs) = self.schedule(edges);
        let slot = if indexed { 4 } else { 2 };
        if costs[slot] <= costs[slot + 1] {
            for (t, w) in table.iter_mut().zip(self.rows) {
                add(window(w), t)
            }
            return;
        }
        let mut prefix = [0u16; C];
        sweep(edges, |span, i, close, reset| {
            if reset {
                prefix.fill(0);
            }
            if let Some(w) = span {
                add(w, &mut prefix);
            }
            let values = &mut table[i];
            if close {
                for (value, &total) in values.iter_mut().zip(&prefix) {
                    *value = total - *value
                }
            } else {
                *values = prefix;
            }
        })
    }
}
