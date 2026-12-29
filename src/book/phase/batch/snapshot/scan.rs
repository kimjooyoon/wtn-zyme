use super::{HEAD, MAX_FRAME, R, WIDTH, sweep};
use sha2::{Digest, Sha256};
use std::io::{BufRead, ErrorKind};

const LINE: &[u8] = b"phase_counts c";
const NEXT: &[u8] = b"c";
const LIMIT: usize = super::super::super::LIMIT;
pub const MAX_INPUT: usize = (LINE.len() - 1) * sweep::MAX_ROWS + 7 * sweep::MAX_READS;

const INLINE: usize = HEAD + (64 - HEAD) / WIDTH * WIDTH;
pub(super) struct Scan {
    frame: [u8; INLINE],
    spill: Vec<u8>,
    pub size: usize,
    pub n: usize,
    pub positions: usize,
    pub digest: [u8; 32],
}

impl Scan {
    pub fn source(&self) -> &[u8] {
        if self.spill.is_empty() {
            &self.frame[..HEAD + self.n * WIDTH]
        } else {
            &self.spill
        }
    }
    pub fn parse(mut input: impl BufRead, pin: &[u8; 32], limit: u32) -> R<Self> {
        let mut state = Self {
            frame: [0; INLINE],
            spill: Vec::new(),
            size: 0,
            n: 0,
            positions: 0,
            digest: [0; 32],
        };
        state.frame[..2].copy_from_slice(&[super::super::OP, 1]);
        state.frame[2..34].copy_from_slice(pin);
        state.frame[34..HEAD].copy_from_slice(&limit.to_le_bytes());
        let mut hash = Sha256::new();
        let mut part = LINE;
        let (mut first, mut width) = (0, 0usize);
        let (mut value, mut digits) = (0u32, 0);
        loop {
            let mut src = match input.fill_buf() {
                Ok([]) => break,
                Ok(part) => &part[..part.len().min(8192)],
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(_) => return Err((11, state.n)),
            };
            let n = src.len();
            state.size += n;
            if state.size > MAX_INPUT {
                return Err((4, state.n));
            }
            hash.update(src);
            while !src.is_empty() {
                if state.n == sweep::MAX_ROWS {
                    return Err((4, state.n));
                }
                if !part.is_empty() {
                    let k = src.len().min(part.len());
                    if src[..k] != part[..k] {
                        return Err((27, state.n));
                    }
                    part = &part[k..];
                    src = &src[k..];
                }
                while let Some((&c, tail)) = src.split_first() {
                    src = tail;
                    if c.is_ascii_digit() {
                        if digits != 0 && value == 0 || digits == 5 {
                            return Err((27, state.n));
                        }
                        value = value * 10 + u32::from(c - b'0');
                        digits += 1;
                        continue;
                    }
                    if digits == 0 || value > u32::from(u16::MAX) {
                        return Err((27, state.n));
                    }
                    if width == 0 {
                        first = value
                    } else if value != first + width as u32 {
                        return Err((27, state.n));
                    }
                    width += 1;
                    state.positions += 1;
                    digits = 0;
                    value = 0;
                    if c == b' ' {
                        if width == LIMIT {
                            return Err((4, state.n));
                        }
                        part = NEXT;
                    } else if c == b'\n' {
                        let start = HEAD + state.n * WIDTH;
                        let (a, b) = ((first as u16).to_le_bytes(), (width as u16).to_le_bytes());
                        let bytes = [a[0], a[1], b[0], b[1]];
                        if start < INLINE {
                            state.frame[start..start + WIDTH].copy_from_slice(&bytes);
                        } else {
                            if state.spill.is_empty() {
                                state.spill.reserve_exact(MAX_FRAME);
                                state.spill.extend_from_slice(&state.frame);
                            }
                            state.spill.extend_from_slice(&bytes);
                        }
                        state.n += 1;
                        width = 0;
                        part = LINE;
                    } else {
                        return Err((27, state.n));
                    }
                    break;
                }
            }
            input.consume(n);
        }
        if state.n == 0 || part != LINE {
            return Err((27, state.n));
        }
        state.digest = hash.finalize().into();
        Ok(state)
    }
}

#[cfg(test)]
#[test]
fn boundary_preserves_full_header_and_last_range() {
    let rows = (INLINE - HEAD) / WIDTH;
    let pin = [0x91; 32];
    for n in [1, rows, rows + 1, sweep::MAX_ROWS] {
        let data = b"phase_counts c5 c6\n".repeat(n);
        let s = Scan::parse(&data[..], &pin, 98317).unwrap();
        assert_eq!(s.spill.capacity() == 0, n <= rows);
        assert_eq!(s.source().len(), HEAD + n * WIDTH);
        assert_eq!(&s.source()[..2], &[127, 1]);
        assert_eq!(&s.source()[2..34], &pin);
        assert_eq!(&s.source()[34..HEAD], &98317u32.to_le_bytes());
        assert_eq!(s.source()[HEAD..], [5, 0, 2, 0].repeat(n));
    }
}
