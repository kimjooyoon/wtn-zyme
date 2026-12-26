use super::{Book, Event, MAX_EVENTS, R, Receipt};
use serde_json::{Value, json};
use std::io::Write;

pub const ID: u8 = 69;
const WIDTH: [usize; 11] = [1, 6, 6, 1, 4, 4, 6, 6, 6, 6, 6];
pub(crate) const ALL: u16 = (1 << WIDTH.len()) - 1;
const BYTES: usize = 9;
const _: () = assert!((MAX_EVENTS as u64) * 1_000_000_000 < 1 << 48);

pub(crate) fn columns(mask: u64) -> R<u16> {
    if mask & 1 == 0 || mask > u64::from(ALL) {
        return Err((27, 0));
    }
    Ok(mask as u16)
}

pub fn shape() -> Value {
    json!([
        51,
        ID,
        1,
        [0, MAX_EVENTS, ALL],
        [[0, 2, 1], [1, BYTES, [1, 2, 2, 4]]],
        [[38, [0, 1], WIDTH]],
        [[0, 1, 3], [0, 32, 32], [32, 8, 8, 8, 8]]
    ])
}

#[derive(Clone, Copy)]
pub struct Tape<'a> {
    select: u16,
    rows: &'a [[u8; BYTES]],
}

impl<'a> Tape<'a> {
    pub const MAX_BYTES: usize = 2 + BYTES * MAX_EVENTS;

    pub fn parse(data: &'a [u8]) -> R<Self> {
        let [lo, hi, tail @ ..] = data else {
            return Err((9, 0));
        };
        let select = columns(u16::from_le_bytes([*lo, *hi]).into())?;
        let (rows, rest) = tail.as_chunks::<BYTES>();
        if !rest.is_empty() {
            return Err((25, rows.len()));
        }
        if !(1..=MAX_EVENTS).contains(&rows.len()) {
            return Err((4, rows.len()));
        }
        Ok(Self { select, rows })
    }

    pub fn events(self) -> impl ExactSizeIterator<Item = Event> + Clone + 'a {
        self.rows.iter().map(|&[op, a, b, c, d, e, f, g, h]| {
            [
                op as u64,
                u16::from_le_bytes([a, b]) as u64,
                u16::from_le_bytes([c, d]) as u64,
                u32::from_le_bytes([e, f, g, h]) as u64,
            ]
        })
    }

    pub fn output_len(self) -> usize {
        self.rows.len()
            * WIDTH
                .iter()
                .enumerate()
                .filter(|(j, _)| self.select & (1 << j) != 0)
                .map(|(_, n)| n)
                .sum::<usize>()
    }

    #[inline(always)]
    fn encode(self, row: Receipt, buf: &mut [u8; 52]) -> R<usize> {
        let mut mask = self.select;
        let mut end = 0;
        while mask != 0 {
            let j = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let width = WIDTH[j];
            if row[j] >> (8 * width) != 0 {
                return Err((7, j));
            }
            buf[end..end + width].copy_from_slice(&row[j].to_le_bytes()[..width]);
            end += width;
        }
        Ok(end)
    }

    pub fn write(self, mut book: Book<64, true>, read: bool, mut out: impl Write) -> R<()> {
        if !read && self.rows.len() > MAX_EVENTS - book.len() {
            return Err((4, self.rows.len()));
        }
        let mut buf = [0; 52];
        for (i, e) in self.events().enumerate() {
            if self.select == 1 {
                let ok = if read {
                    e[0] < 2 && book.prepare(e).is_some()
                } else {
                    book.advance(e)?.is_some()
                };
                out.write_all(&[u8::from(ok)]).map_err(|_| (11, i))?;
                continue;
            }
            let row = if read {
                book.observe(e)
            } else {
                book.apply(e)?
            };
            let size = self.encode(row, &mut buf)?;
            out.write_all(&buf[..size]).map_err(|_| (11, i))?;
        }
        Ok(())
    }

    pub(crate) fn run(self) -> R<Vec<u8>> {
        let mut out = Vec::with_capacity(self.output_len());
        self.write(Book::default(), false, &mut out)?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projections() {
        let mut data = vec![1, 0];
        let mut rows = vec![];
        let mut model = Book::<64, false>::default();
        for i in 0..8u16 {
            for (op, a, b, n) in [
                (2, 65535, 0, 1_000_000_000u32),
                (3, i, 0, 100),
                (5, i, i, 33),
                (1, i, i, 0),
                (6, i, i, 0),
                (7, i, 65535, 51),
                (4, 65535, 0, 42),
                (4, 0, 0, 0),
                (8, i, i, 40),
                (0, 65535, 0, 0),
            ] {
                data.push(op);
                data.extend(a.to_le_bytes());
                data.extend(b.to_le_bytes());
                data.extend(n.to_le_bytes());
                rows.push(
                    model
                        .apply([op.into(), a.into(), b.into(), n.into()])
                        .unwrap(),
                );
            }
        }
        for mask in 1..=ALL {
            data[..2].copy_from_slice(&mask.to_le_bytes());
            let tape = Tape::parse(&data);
            if mask & 1 == 0 {
                assert!(matches!(tape, Err((27, 0))));
                continue;
            }
            let tape = tape.unwrap();
            let out = tape.run().unwrap();
            assert_eq!(out.len(), tape.output_len());
            let mut bytes = out.as_slice();
            for row in &rows {
                for (j, &n) in [1, 6, 6, 1, 4, 4, 6, 6, 6, 6, 6].iter().enumerate() {
                    if mask & (1 << j) != 0 {
                        let (v, rest) = bytes.split_at(n);
                        let mut buf = [0; 8];
                        buf[..n].copy_from_slice(v);
                        assert_eq!(u64::from_le_bytes(buf), row[j]);
                        bytes = rest;
                    }
                }
            }
            assert!(bytes.is_empty());
        }
    }

    #[test]
    fn exact_bounds() {
        let mut data = vec![5, 0];
        for _ in 0..MAX_EVENTS {
            data.extend([2, 255, 255, 0, 0]);
            data.extend(1_000_000_000u32.to_le_bytes());
        }
        let tape = Tape::parse(&data).unwrap();
        let out = tape.run().unwrap();
        assert_eq!(out.len(), MAX_EVENTS * 7);
        assert_eq!(
            &out[out.len() - 6..],
            &65_536_000_000_000u64.to_le_bytes()[..6]
        );
        let mut row = [0; 11];
        row[2] = 1 << 48;
        assert_eq!(tape.encode(row, &mut [0; 52]), Err((7, 2)));
        data.extend([0; 9]);
        assert!(matches!(Tape::parse(&data), Err((4, 65537))));
        data.pop();
        assert!(matches!(Tape::parse(&data), Err((25, 65536))));
    }
}
