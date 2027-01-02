use super::*;

const WORDS: usize = LIMIT / 8;
type Record = [u64; WORDS];

pub struct Rows {
    shape: Shape,
    records: [Record; LIMIT + 1],
    ends: [u8; LIMIT + 1],
    unknown: Option<[u8; 3]>,
}

fn ids(mut mask: u128, mut f: impl FnMut(usize)) {
    while mask != 0 {
        f(mask.trailing_zeros() as usize);
        mask &= mask - 1;
    }
}

impl Trace {
    pub fn origin_rows(&self) -> Rows {
        let shape = Shape::new(self);
        let mut rows = Rows {
            shape,
            records: [[0; WORDS]; LIMIT + 1],
            ends: [0; LIMIT + 1],
            unknown: None,
        };
        let mut bins = bins();
        for (i, word) in self.instructions().take(shape.len).enumerate() {
            let p = Partition::step(&mut bins, word);
            let mut place = |token| {
                let byte = (token as u64) << ((i % 8) * 8);
                ids(p.matching(token) & shape.domain, |seed| {
                    rows.records[seed][i / 8] |= byte
                });
            };
            if word[1] >= LOST {
                place(b'?');
                rows.unknown = Some([i as u8, word[0], word[1] ^ LOST]);
                break;
            }
            for token in b'1'..=b'7' {
                place(token);
            }
        }
        for (end, mask) in bins.into_iter().enumerate() {
            ids(mask & shape.domain, |id| rows.ends[id] = end as u8);
        }
        rows
    }
}

fn pack(pattern: &[u8]) -> (Record, Record) {
    let mut padded = [b'.'; LIMIT];
    padded[..pattern.len()].copy_from_slice(pattern);
    let values = padded.as_chunks::<8>().0;
    let words = std::array::from_fn(|i| u64::from_le_bytes(values[i]));
    let known = words.map(|w| ((w >> 4) & 0x0101010101010101) * 255);
    (words, known)
}

impl Rows {
    pub fn query(&self, pattern: &[u8]) -> R<Matches> {
        self.shape.validate(pattern)?;
        let (values, known) = pack(pattern);
        let mut furthest = 0;
        let mut starts = 0;
        let mut ends = 0;
        'seed: for (id, row) in self.records[..self.shape.domain.count_ones() as usize]
            .iter()
            .enumerate()
        {
            for i in 0..WORDS {
                let mismatch = (row[i] ^ values[i]) & known[i];
                if mismatch != 0 {
                    furthest = furthest.max(i * 8 + mismatch.trailing_zeros() as usize / 8);
                    continue 'seed;
                }
            }
            starts |= 1u128 << id;
            ends |= 1u128 << self.ends[id];
        }
        if starts == 0 {
            return Ok(Matches::empty(furthest));
        }
        Ok(Matches {
            starts,
            ends: if self.shape.loss { 0 } else { ends },
            first_empty: None,
            unknown: self.unknown,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_byte_at_every_offset_is_exact_or_refused() {
        let trace = Trace::parse(
            &json!(0),
            &json!([[2, 0, 1, 2, 0, 1, 1]]),
            &json!(vec![[1, 1, 0]; 64]),
        )
        .unwrap();
        let rows = trace.origin_rows();
        for i in 0..64 {
            for c in 0..=u8::MAX {
                let mut pattern = [b'.'; 64];
                pattern[i] = c;
                let observed = rows.query(&pattern);
                let expected = match c {
                    b'.' => 3,
                    b'1' => 1,
                    b'6' => 2,
                    b'2'..=b'5' | b'7' => 0,
                    _ => {
                        assert_eq!(observed, Err((27, i)));
                        continue;
                    }
                };
                let res = observed.unwrap();
                assert_eq!((res.starts, res.ends), (expected, expected));
                assert_eq!(res.first_empty, (expected == 0).then_some(i as u8));
            }
        }
    }
}
