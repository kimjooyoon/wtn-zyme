use super::*;

fn count(book: &PhaseBook, low: usize, width: usize) -> [usize; 2] {
    book.sum(Span {
        start: low as u16,
        len: width as u16,
        step: i32::from(width > 1),
        weight: 1,
    })
}

impl Batch<'_> {
    pub(super) fn affine(&self) -> Option<[i32; 4]> {
        let frame = match self.storage {
            Storage::Frame(frame) => frame,
            Storage::Packed(t) => return t.affine(),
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

    fn replicate(&self, mut row: Vec<u8>) -> R<Vec<u8>> {
        let size = row.len().checked_mul(self.rows()).ok_or((4, 0))?;
        if size > self.limit {
            return Err((4, self.limit / row.len()));
        }
        row.reserve_exact(size - row.len());
        while row.len() < size {
            row.extend_from_within(..row.len().min(size - row.len()));
        }
        Ok(row)
    }

    fn fold<const N: usize>(
        &self,
        mut visit: impl FnMut(usize, usize, &mut [usize; N]) -> R<()>,
    ) -> R<Vec<[u16; N]>> {
        let mut rows = vec![[0; N]; self.rows()];
        let mut totals = [0; N];
        for (lo, end, index, close) in self.steps() {
            if lo < end {
                visit(lo, end, &mut totals)?;
            }
            for (slot, value) in rows[index].iter_mut().zip(totals) {
                let base = if close { usize::from(*slot) } else { 0 };
                *slot = value
                    .checked_sub(base)
                    .and_then(|v| u16::try_from(v).ok())
                    .ok_or((31, index))?;
            }
        }
        Ok(rows)
    }

    fn emit(
        &self,
        mut append: impl FnMut(usize, usize, usize, &mut Vec<u8>) -> R<()>,
    ) -> R<Vec<u8>> {
        let mut output = Vec::with_capacity((self.rows() * 80).min(self.limit));
        for (i, (lo, width)) in self.storage.ranges().enumerate() {
            append(i, lo, width, &mut output)?;
            if output.len() > self.limit {
                return Err((4, i));
            }
        }
        Ok(output)
    }

    pub fn indexed(&self, book: &PhaseBook) -> R<Vec<u8>> {
        if self.repeat {
            let (lo, width) = self.storage.ranges().next().unwrap();
            let [a, b] = count(book, lo, width);
            let mut row = Vec::with_capacity(80);
            render::append_counts(&mut row, width.checked_sub(a + b).ok_or((31, 0))?, a, b)?;
            return self.replicate(row);
        }
        let table = if self.prefer_fold() {
            Some(self.fold::<2>(|lo, end, total| {
                let [a, b] = count(book, lo, end - lo);
                total[0] += a;
                total[1] += b;
                Ok(())
            })?)
        } else {
            None
        };
        self.emit(|i, lo, width, out| {
            let [a, b] = table
                .as_ref()
                .map_or_else(|| count(book, lo, width), |t| t[i].map(usize::from));
            render::append_counts(out, width.checked_sub(a + b).ok_or((31, i))?, a, b)
        })
    }

    pub(super) fn prefer_fold(&self) -> bool {
        let [lo, hi] = self.bounds.map(usize::from);
        if self.cost.is_none()
            && let Storage::Packed(t) = self.storage
            && t.fold_cheaper(words(lo, hi + 1))
        {
            return true;
        }
        let cost = self.cost();
        cost[1] < cost[0]
    }

    pub fn snapshot(
        &self,
        day: u64,
        mut phase: impl FnMut(u16) -> Option<&'static str>,
    ) -> R<Vec<u8>> {
        if self.repeat {
            let mut table = render::Labels::default();
            for id in self.bounds[0]..=self.bounds[1] {
                table
                    .push(phase(id).filter(|s| *s != "missing"), 1)
                    .map_err(|_| (31, id as usize))?;
            }
            let mut row = Vec::with_capacity(80);
            table.ordered(&mut row, day, &mut Default::default())?;
            return self.replicate(row);
        }
        let mut names = [None; render::LABELS];
        let mut used = 0;
        let rows = self.fold::<{ render::LABELS }>(|lo, end, prefix| {
            for id in lo..end {
                let name = phase(id as u16).filter(|n| *n != "missing");
                let k = match names[..used].iter().position(|&s| s == name) {
                    Some(k) => k,
                    None => {
                        *names.get_mut(used).ok_or((31, id))? = name;
                        used += 1;
                        used - 1
                    }
                };
                prefix[k] += 1;
            }
            Ok(())
        })?;
        let mut order = Default::default();
        self.emit(|i, _, width, out| {
            let mut table = render::Labels::default();
            let mut total = 0;
            for (key, &name) in names[..used].iter().enumerate() {
                let n = usize::from(rows[i][key]);
                table.push(name, n)?;
                total += n;
            }
            if total != width {
                return Err((31, i));
            }
            table.ordered(out, day, &mut order)
        })
    }
}
