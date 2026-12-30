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

fn matches_ten<const N: usize>(src: &[u8], base: u64) -> bool {
    if src.len() < 9 * N + 8 {
        return false;
    }
    let mut diff = 0;
    for i in 0..10 {
        let k = i * N;
        let expected = base | ((i as u64) << ((N - 2) * 8));
        let actual = u64::from_le_bytes(src[k..k + 8].try_into().unwrap());
        diff |= actual ^ expected;
    }
    diff & (u64::MAX >> ((7 - N) * 8)) == 0
}

fn ten(src: &[u8], id: u32) -> Option<usize> {
    if !id.is_multiple_of(10) || id > u32::from(u16::MAX) - 9 {
        return None;
    }
    let pair = u64::from(id / 100 % 10) | (u64::from(id / 10 % 10) << 8);
    let triple = u64::from(id / 1000 % 10) | pair << 8;
    match id {
        10000.. => matches_ten::<7>(
            src,
            u64::from_le_bytes(*b"c00000 c") | triple << 16 | u64::from(id / 10000) << 8,
        )
        .then_some(70),
        1000.. => {
            matches_ten::<6>(src, u64::from_le_bytes(*b"c0000 c\0") | triple << 8).then_some(60)
        }
        100.. => {
            matches_ten::<5>(src, u64::from_le_bytes(*b"c000 c\0\0") | pair << 8).then_some(50)
        }
        _ => None,
    }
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
                        if width >= 4 {
                            while width + 10 < LIMIT
                                && let Some(n) = ten(src, first + width as u32)
                            {
                                src = &src[n..];
                                width += 10;
                                state.positions += 10;
                            }
                        }
                        if let Some(rest) = src.strip_prefix(NEXT) {
                            src = rest;
                            part = &[];
                            continue;
                        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write;

    fn words(id: u32) -> Vec<u8> {
        let mut s = String::new();
        for n in id..=id + 10 {
            write!(s, "c{n} ").unwrap();
        }
        s.into_bytes()
    }

    #[test]
    fn all_decimal_boundaries_and_skipped_prefixes() {
        for n in 0..=65536 {
            if n % 10 != 0 || !(100..=65520).contains(&n) {
                assert_eq!(ten(&[0; 80], n), None);
                if n % 10 == 0 {
                    assert_eq!(ten(&words(n), n), None);
                }
                continue;
            }
            let src = words(n);
            let end = src.iter().rposition(|b| *b == b'c').unwrap();
            assert_eq!(ten(&src, n), Some(end));
            assert_eq!(ten(&src[..end], n), None);
            assert_eq!(ten(&src, n + 10), None);
        }
    }

    #[test]
    fn every_byte_of_the_consumed_group_and_next_marker_is_checked() {
        for id in [100, 990, 1000, 9990, 10000, 65520] {
            let mut b = words(id);
            let end = ten(&b, id).unwrap();
            for i in 0..b.len() {
                let original = b[i];
                for value in 0..=u8::MAX {
                    b[i] = value;
                    assert_eq!(ten(&b, id).is_some(), i > end || value == original);
                }
                b[i] = original;
            }
        }
    }
}
