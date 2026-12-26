use super::*;
use sha2::{Digest, Sha256};

pub(super) fn trace_hash(words: &[u64]) -> String {
    let mut hash = Sha256::new();
    let (blocks, tail) = words.as_chunks::<64>();
    for block in blocks {
        hash.update(block.map(u64::to_le_bytes).as_flattened());
    }
    for word in tail {
        hash.update(word.to_le_bytes());
    }
    hex::encode(hash.finalize())
}

#[derive(Debug, PartialEq)]
pub(super) struct Mismatch(pub usize, pub Option<u64>, pub Option<u64>);

struct Compare<'a> {
    expected: &'a [u64],
    offset: usize,
    first: Option<Mismatch>,
}

impl<'a> Compare<'a> {
    fn new(expected: &'a [u64]) -> Self {
        Self {
            expected,
            offset: 0,
            first: None,
        }
    }

    fn push(&mut self, chunk: &[u64]) {
        if self.first.is_some() {
            return;
        }
        let suffix = &self.expected[self.offset..];
        if suffix.starts_with(chunk) {
            self.offset += chunk.len();
            return;
        }
        let i = suffix
            .iter()
            .zip(chunk)
            .position(|(a, b)| a != b)
            .unwrap_or(suffix.len());
        self.first = Some(Mismatch(
            self.offset + i,
            suffix.get(i).copied(),
            Some(chunk[i]),
        ));
    }

    fn finish(self) -> Option<Mismatch> {
        self.first.or_else(|| {
            self.expected
                .get(self.offset)
                .map(|&x| Mismatch(self.offset, Some(x), None))
        })
    }
}

impl Flow {
    fn observe(&self, id: u8, rows: &[Row], mut put: impl FnMut(&[u64])) -> R<usize> {
        let result = self.execute(id, rows.iter().map(Ok), |i, e, r| {
            put(&[i as u64]);
            if let Some(e) = e {
                put(&e)
            }
            put(r);
            Ok(())
        })?;
        put(&[result.consumed as u64, result.emitted as u64]);
        put(&result.state);
        put(&result.last);
        Ok(result.memory)
    }

    pub(super) fn reference(&self, rows: &[Row]) -> R<(Vec<u64>, usize)> {
        let mut words = if self.program.direct() {
            let width = if self.view % 2 == 1 { 8 } else { 11 };
            let headers = if self.view < 2 {
                (5 + width) * rows.len()
            } else {
                0
            };
            Vec::with_capacity(headers + 2 + width)
        } else {
            Vec::new()
        };
        let base = self.observe(0, rows, |xs| words.extend_from_slice(xs))?;
        Ok((words, base))
    }

    pub(super) fn compare(
        &self,
        id: u8,
        rows: &[Row],
        expected: &[u64],
    ) -> R<(Option<Mismatch>, usize)> {
        let mut c = Compare::new(expected);
        let mem = self.observe(id, rows, |xs| c.push(xs))?;
        Ok((c.finish(), mem))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trace_preserves_word_order_and_all_tails() {
        let words: Vec<_> = (0..=512u64)
            .map(|i| u64::MAX.wrapping_sub(i.wrapping_mul(0x0807_0605_0403_0201)))
            .collect();
        let mut exact = Sha256::new();
        for n in 0..=words.len() {
            assert_eq!(
                trace_hash(&words[..n]),
                hex::encode(exact.clone().finalize())
            );
            if let Some(w) = words.get(n) {
                exact.update(w.to_le_bytes());
            }
        }
    }

    #[test]
    fn first_mismatch_survives_all_partitions() {
        let data: Vec<_> = (0..37).collect();
        for a in 0..=data.len() {
            for b in 0..=data.len() {
                for size in [1, 3, 4, 8, 11, 16, 40] {
                    let mut c = Compare::new(&data[..a]);
                    for xs in data[..b].chunks(size) {
                        c.push(xs);
                        c.push(&[]);
                    }
                    let i = a.min(b);
                    assert_eq!(
                        c.finish(),
                        (a != b).then(|| Mismatch(
                            i,
                            data[..a].get(i).copied(),
                            data[..b].get(i).copied()
                        ))
                    );
                }
            }
        }
    }

    #[test]
    fn checks_every_observable_word() {
        for src in [
            include_str!("../../streams/0.json"),
            include_str!("../../streams/1.json"),
            include_str!("../../streams/2.json"),
            include_str!("../../streams/3.json"),
        ] {
            let f = Flow::from_slice(src.as_bytes()).unwrap();
            let rows = if f.width() == 4 {
                vec![
                    Row::Event([2, 1, 0, 12]),
                    Row::Event([2, 2, 0, 0]),
                    Row::Event([3, 0, 0, 1]),
                ]
            } else {
                vec![
                    Row::Wide(vec![1, 2]),
                    Row::Wide(vec![3, 0]),
                    Row::Wide(vec![7, 1]),
                ]
            };
            let (mut words, _) = f.reference(&rows).unwrap();
            for id in f.strategies() {
                assert_eq!(f.compare(id, &rows, &words).unwrap().0, None);
                for i in 0..words.len() {
                    words[i] ^= 1;
                    assert_eq!(
                        f.compare(id, &rows, &words).unwrap().0,
                        Some(Mismatch(i, Some(words[i]), Some(words[i] ^ 1)))
                    );
                    words[i] ^= 1;
                }
            }
        }
    }
}
