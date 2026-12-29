use super::super::render::LABELS;
use super::{
    MAX, Matrix, PhaseBook, R, Seq,
    schedule::{MEDIUM, SHORT},
};

const MASKS: [u64; 64] = {
    let mut masks = [0; 64];
    let mut i = 1;
    while i < 64 {
        let mut bit = 0;
        while bit < 64 {
            masks[i] |= 1u64 << bit;
            bit += i;
        }
        i += 1;
    }
    masks
};

impl Seq {
    fn visit(self, book: &PhaseBook, mut use_word: impl FnMut(usize, [u64; 3])) {
        let mut at = self.start;
        let end = self.last();
        while at <= end {
            let index = at / 64;
            let shift = at % 64;
            let high = if index == end / 64 { end % 64 } else { 63 };
            let bits = if self.step >= 64 { 1 } else { MASKS[self.step] };
            let mask = (bits << shift) & (u64::MAX >> (63 - high));
            let [a, b] = book.word(index);
            use_word(index, [mask & !(a | b), a & mask, b & mask]);
            at += ((high - shift) / self.step + 1) * self.step;
        }
    }
}

impl Matrix<'_> {
    pub fn indexed(&self, book: &PhaseBook) -> R<Vec<u8>> {
        let mut first = [usize::MAX; 3];
        self.base.visit(book, |word, values| {
            for (i, bits) in values.into_iter().enumerate() {
                if bits != 0 && first[i] == usize::MAX {
                    first[i] = word * 64 + bits.trailing_zeros() as usize
                }
            }
        });
        let mut order = [0, 1, 2];
        order.sort_unstable_by_key(|&i| first[i]);
        let names = order.map(|i| ["missing", "offered", "cancelled"][i]);
        let n = first.iter().filter(|&&v| v != usize::MAX).count();
        self.evaluate(0, &names[..n], true, |w, row: &mut [u16; 3]| {
            self.base.project(w).visit(book, |_, values| {
                for (counter, i) in row.iter_mut().zip(order) {
                    *counter += values[i].count_ones() as u16
                }
            })
        })
    }

    pub fn snapshot(
        &self,
        day: u64,
        mut lookup: impl FnMut(u16) -> Option<&'static str>,
    ) -> R<Vec<u8>> {
        let mut small = [0; 64];
        let mut large;
        let size = self.base.n.div_ceil(2);
        let codes = if size <= small.len() {
            &mut small[..size]
        } else {
            large = vec![0; size];
            &mut large[..]
        };
        let mut names = [""; LABELS];
        let mut used = 0;
        for i in 0..self.base.n {
            let id = self.base.start + i * self.base.step;
            let name = lookup(id as u16).unwrap_or("missing");
            let code = if let Some(k) = names[..used].iter().position(|&s| s == name) {
                k
            } else {
                *names.get_mut(used).ok_or((31, i))? = name;
                used += 1;
                used - 1
            };
            codes[i / 2] |= (code as u8) << (4 * (i % 2));
        }
        self.evaluate(day, &names[..used], false, |w, row: &mut [u16; LABELS]| {
            for i in (w.start..=w.last()).step_by(w.step) {
                row[usize::from(codes[i / 2] >> (4 * (i % 2)) & 15)] += 1;
            }
        })
    }

    fn evaluate<const C: usize>(
        &self,
        day: u64,
        names: &[&str],
        indexed: bool,
        add: impl FnMut(Seq, &mut [u16; C]),
    ) -> R<Vec<u8>> {
        if self.rows.len() <= SHORT {
            self.table::<C, SHORT, { 2 * SHORT }>(day, names, indexed, add)
        } else if self.rows.len() <= MEDIUM {
            self.table::<C, MEDIUM, { 2 * MEDIUM }>(day, names, indexed, add)
        } else {
            self.table::<C, MAX, { 2 * MAX }>(day, names, indexed, add)
        }
    }

    #[inline(never)]
    fn table<const C: usize, const N: usize, const E: usize>(
        &self,
        day: u64,
        names: &[&str],
        indexed: bool,
        add: impl FnMut(Seq, &mut [u16; C]),
    ) -> R<Vec<u8>> {
        let mut values = [[0; C]; N];
        let rows = &mut values[..self.rows.len()];
        self.fill(rows, &mut [[0; 4]; E], indexed, add);
        self.render(day, names, rows)
    }

    #[inline(never)]
    fn render<const C: usize>(
        &self,
        day: u64,
        names: &[&str],
        rows: &mut [[u16; C]],
    ) -> R<Vec<u8>> {
        let mut out =
            Vec::with_capacity((160 + self.rows.len() * (3 + 4 * names.len())).min(self.limit));
        out.extend(br#"{"columns":"#);
        serde_json::to_writer(&mut out, names).map_err(|_| (11, 0))?;
        out.extend(br#","day":"#);
        serde_json::to_writer(&mut out, &day).map_err(|_| (11, 0))?;
        out.extend(br#","revision":""#);
        out.extend(hex::encode(self.revision).as_bytes());
        out.extend(br#"","rows":["#);
        for (i, values) in rows.iter_mut().enumerate() {
            if i != 0 {
                out.push(b',')
            }
            let row = &mut values[..names.len()];
            for v in row.iter_mut() {
                *v *= self.repeat as u16
            }
            serde_json::to_writer(&mut out, row).map_err(|_| (11, i))?;
            if out.len() + 2 > self.limit {
                return Err((4, i));
            }
        }
        out.extend(b"]}");
        Ok(out)
    }
}
