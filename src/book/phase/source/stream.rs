use super::{HEAD, LIMIT, LITERAL, MAX_INPUT, Plan, R, check, commands, fold, lower, mode};
use std::io::{BufRead, Read};

const ZERO: u32 = u16::MAX as u32 + 1;
const PREFIX: u32 = ZERO + 1;

#[derive(Clone, Copy)]
struct Word(u32);

impl Word {
    fn push(self, b: u8) -> Option<Self> {
        let d = b.wrapping_sub(b'0');
        if d < 10 {
            let next = self.0 * 10 + u32::from(d);
            (next < ZERO).then_some(Self(if next == 0 { ZERO } else { next }))
        } else {
            (b == b'c' && self.0 == PREFIX).then_some(Self(0))
        }
    }
    fn value(self) -> Option<u16> {
        match self.0 {
            PREFIX | 0 => None,
            ZERO => Some(0),
            id => u16::try_from(id).ok(),
        }
    }
}

fn row(src: &mut impl BufRead, mut visit: impl FnMut(usize, u16) -> R<()>) -> R<usize> {
    let mut word = Word(PREFIX);
    let mut n = 0;
    loop {
        let buf = src.fill_buf().map_err(|_| (11, n))?;
        if buf.is_empty() {
            return Err((27, n));
        }
        for (pos, &b) in buf.iter().enumerate() {
            if b == b' ' || b == b'\n' {
                if n == LIMIT {
                    return Err((4, n));
                }
                visit(n, word.value().ok_or((27, n))?)?;
                n += 1;
                if b == b'\n' {
                    src.consume(pos + 1);
                    return Ok(n);
                }
                word = Word(PREFIX);
            } else {
                word = word.push(b).ok_or((27, n))?;
            }
        }
        let used = buf.len();
        src.consume(used);
    }
}

pub(in crate::book) fn directory(
    pin: &[u8; 32],
    input: &mut impl BufRead,
    size: u64,
) -> R<Vec<u8>> {
    if size == 0 || size > MAX_INPUT as u64 {
        return Err((4, 6));
    }
    let mut src = input.take(size);
    let buf = src.fill_buf().map_err(|_| (11, 0))?;
    if buf.len() == size as usize {
        let (mask, args) = commands(buf)?;
        let bytes = lower(pin, mask, args)?;
        check(pin, mask, args, &bytes)?;
        src.consume(size as usize);
        return Ok(bytes);
    }
    let mut mask = mode(&mut src, 0, 0)?;
    let mut bytes = Vec::with_capacity(HEAD + 2 * LIMIT.min(size as usize / 3) + 4);
    bytes.extend([LITERAL, 1, mask]);
    bytes.extend(pin);
    let n = row(&mut src, |_, x| {
        bytes.extend(x.to_le_bytes());
        Ok(())
    })?;
    let words = bytes[HEAD..].as_chunks::<2>().0;
    while src.limit() > 0 {
        let i = mask.count_ones() as usize;
        mask = mode(&mut src, mask, i)?;
        let count = row(&mut src, |k, x| {
            if words.get(k) != Some(&x.to_le_bytes()) {
                return Err((27, i));
            }
            Ok(())
        })?;
        if n != count {
            return Err((27, i));
        }
    }
    let ids = || words.iter().copied().map(u16::from_le_bytes);
    if let Some(packed) = fold(ids().map(Ok))?.0.and_then(|f| f.compact(pin, mask)) {
        let plan = Plan::embedded(&packed, pin)?;
        if packed[2] != mask
            || !plan
                .segments()
                .flat_map(|(x, k)| std::iter::repeat_n(x, k))
                .eq(ids())
        {
            return Err((31, 0));
        }
        return Ok(packed);
    }
    bytes[2] = mask;
    Ok(bytes)
}

#[test]
fn canonical_stream_transitions_agree_with_literal_ids() {
    for n in 0..=u16::MAX {
        let mut raw = format!("c{n}").into_bytes();
        let state = raw
            .iter()
            .try_fold(Word(PREFIX), |w, &b| w.push(b))
            .unwrap();
        assert_eq!(state.value(), Some(n));
        for b in b'0'..=b'9' {
            raw.push(b);
            assert_eq!(state.push(b).and_then(Word::value), super::id(&raw, 0).ok());
            raw.pop();
        }
    }
    for b in 0..=u8::MAX {
        assert_eq!(Word(PREFIX).push(b).is_some(), b == b'c');
        assert_eq!(Word(0).push(b).is_some(), b.is_ascii_digit());
        assert!(Word(ZERO).push(b).is_none());
    }
}
