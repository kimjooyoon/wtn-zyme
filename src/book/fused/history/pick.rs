use super::{History, R, Revision, Sha256, Value, json, recovery};
use sha2::Digest;

pub const OP: u8 = 121;
pub const PREFIX: u8 = 122;
pub const PREFIX_MAX: usize = HEADER + WIDTH;
const WIDTH: usize = recovery::MAX.div_ceil(8);
const HEADER: usize = 36;
pub const WIRE: usize = super::WIRE + HEADER + WIDTH;

#[derive(Debug, PartialEq, Eq)]
pub struct Selection {
    bits: [u8; WIDTH],
    n: usize,
    kept: usize,
    runs: usize,
}

impl Selection {
    pub fn new(n: usize, indices: &[i64]) -> R<Self> {
        if !(1..=recovery::MAX).contains(&n) || !(1..=n).contains(&indices.len()) {
            return Err((4, 0));
        }
        let mut result = Self::empty(n);
        let mut cursor = 0;
        for &raw in indices {
            let i = if raw < 0 { raw + n as i64 } else { raw };
            let i = usize::try_from(i).map_err(|_| (25, result.kept))?;
            result.add(i, 1, &mut cursor)?;
        }
        Ok(result)
    }

    fn empty(n: usize) -> Self {
        Self {
            bits: [0; WIDTH],
            n,
            kept: 0,
            runs: 0,
        }
    }

    fn add(&mut self, start: usize, len: usize, cursor: &mut usize) -> R<()> {
        if start < *cursor || start >= self.n || len == 0 || len > self.n - start {
            return Err((25, self.kept));
        }
        self.runs += usize::from(self.kept == 0 || *cursor != start);
        *cursor = start + len;
        for i in start..*cursor {
            self.bits[i / 8] |= 1 << (i % 8);
        }
        self.kept += len;
        Ok(())
    }

    pub fn includes(&self, i: usize) -> bool {
        i < self.n && self.bits[i / 8] & (1 << (i % 8)) != 0
    }

    pub fn grant(&self, original: &Revision) -> Revision {
        Sha256::new()
            .chain_update(b"zyme.event.pick.1\0")
            .chain_update(original)
            .chain_update((self.n as u16).to_le_bytes())
            .chain_update(&self.bits[..self.n.div_ceil(8)])
            .finalize()
            .into()
    }

    fn layout(&self) -> (usize, u8) {
        (self.n.div_ceil(8), 0)
            .min((self.kept * 2, 1))
            .min((self.runs * 4, 2))
    }

    fn encode(&self, key: &Revision, base: &[u8]) -> Vec<u8> {
        let (width, code) = self.layout();
        let mut v = Vec::with_capacity(HEADER + width + base.len());
        v.extend([OP, 1, code, width as u8]);
        v.extend(key);
        if code == 0 {
            v.extend(&self.bits[..width]);
        } else {
            let mut i = 0;
            while i < self.n {
                if self.includes(i) {
                    v.extend((i as u16).to_le_bytes());
                    if code == 2 {
                        let start = i;
                        while self.includes(i + 1) {
                            i += 1
                        }
                        v.extend(((i - start + 1) as u16).to_le_bytes());
                    }
                }
                i += 1;
            }
        }
        v.extend(base);
        v
    }

    fn decode(n: usize, code: u8, bytes: &[u8]) -> R<Self> {
        if !(1..=recovery::MAX).contains(&n) || bytes.is_empty() || bytes.len() > n.div_ceil(8) {
            return Err((4, 0));
        }
        let mut s = Self::empty(n);
        let mut cursor = 0;
        match code {
            0 => {
                for (pos, &byte) in bytes.iter().enumerate() {
                    let mut b = byte;
                    while b != 0 {
                        let i = pos * 8 + b.trailing_zeros() as usize;
                        s.add(i, 1, &mut cursor)?;
                        b &= b - 1;
                    }
                }
            }
            1 | 2 => {
                let width = code as usize * 2;
                if !bytes.len().is_multiple_of(width) {
                    return Err((25, 0));
                }
                for row in bytes.chunks_exact(width) {
                    let start = u16::from_le_bytes([row[0], row[1]]);
                    let len = if code == 2 {
                        u16::from_le_bytes([row[2], row[3]])
                    } else {
                        1
                    };
                    s.add(start.into(), len.into(), &mut cursor)?;
                }
            }
            _ => return Err((9, 0)),
        }
        if s.kept == 0 || s.layout() != (bytes.len(), code) {
            return Err((27, 0));
        }
        Ok(s)
    }
}

impl<'a> History<'a> {
    pub fn open_pick(frame: &'a [u8], expected: &Revision) -> R<Self> {
        if !(HEADER..=WIRE).contains(&frame.len()) || frame[..2] != [OP, 1] {
            return Err((9, 0));
        }
        let key: &Revision = frame[4..HEADER].try_into().unwrap();
        let (body, base) = frame[HEADER..]
            .split_at_checked(frame[3] as usize)
            .ok_or((25, 0))?;
        let [super::OP, 1, x, y, ..] = base else {
            return Err((9, 0));
        };
        let count = u16::from_le_bytes([*x, *y]) as usize;
        let s = Selection::decode(count, frame[2], body)?;
        if &s.grant(key) != expected {
            return Err((31, 0));
        }
        let mut plan = Self::open(base, key)?;
        plan.pick = Some(Box::new(s));
        Ok(plan)
    }
}

fn parse(n: usize, indices: &Value) -> R<Selection> {
    let list = indices
        .as_array()
        .filter(|a| !a.is_empty() && a.len() <= n && n <= recovery::MAX)
        .ok_or((27, 4))?;
    let indices = list
        .iter()
        .map(|x| x.as_i64().ok_or((27, 4)))
        .collect::<R<Vec<_>>>()?;
    Selection::new(n, &indices)
}

fn short(ticket: &Value, n: &Value, indices: &Value) -> R<(Revision, Selection)> {
    let key = super::post::revision(ticket)?;
    let total = n
        .as_u64()
        .filter(|&j| j > 0 && j <= recovery::MAX as u64)
        .ok_or((27, 3))? as usize;
    Ok((key, parse(total, indices)?))
}

pub(super) fn prefix(ticket: &Value, n: &Value, indices: &Value, cap: &Value) -> R<Value> {
    let cap = cap.as_u64().ok_or((27, 5))?;
    let (key, s) = short(ticket, n, indices)?;
    let (width, code) = s.layout();
    let len = HEADER + width;
    let frame = (2 * len as u64 <= cap).then(|| hex::encode(s.encode(&key, &[])));
    Ok(json!([
        64,
        PREFIX,
        hex::encode(s.grant(&key)),
        [s.n, s.kept, code, width, len],
        frame,
        false
    ]))
}

pub fn release(frame: &Value, expected: &Revision, cap: usize) -> R<Vec<u8>> {
    let [tag, op, ticket, n, indices, zero] = frame.as_array().ok_or((27, 0))?.as_slice() else {
        return Err((27, 0));
    };
    if tag != 64 || op != PREFIX || zero != 0 {
        return Err((27, 1));
    }
    let (key, s) = short(ticket, n, indices)?;
    if &s.grant(&key) != expected {
        return Err((31, 0));
    }
    if HEADER + s.layout().0 > cap {
        return Err((4, 0));
    }
    Ok(s.encode(&key, &[]))
}

pub(super) fn finish(plan: &History<'_>, base: &[u8], indices: &Value, cap: u64) -> R<Value> {
    let s = parse(plan.cuts.len(), indices)?;
    let key = s.grant(&plan.expected);
    let (width, code) = s.layout();
    let len = HEADER + width + base.len();
    let frame = if (len as u64) * 2 <= cap {
        let wire = s.encode(&plan.expected, base);
        History::open_pick(&wire, &key)?;
        Some(hex::encode(wire))
    } else {
        None
    };
    Ok(json!([
        64,
        OP,
        hex::encode(key),
        [
            plan.cuts.len(),
            s.kept,
            plan.positions,
            plan.mask,
            plan.bounds,
            code,
            width,
            len
        ],
        frame,
        false
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(n: usize, ids: &[i64]) -> u8 {
        let picks = Selection::new(n, ids).unwrap();
        let neg = ids.iter().map(|i| i - n as i64).collect::<Vec<_>>();
        assert_eq!(picks, Selection::new(n, &neg).unwrap());
        let bytes = picks.encode(&[7; 32], &[120, 1]);
        let raw = &bytes[HEADER..bytes.len() - 2];
        let spans = 1 + ids.windows(2).filter(|p| p[0] + 1 != p[1]).count();
        assert_eq!(raw.len(), n.div_ceil(8).min(2 * ids.len()).min(spans * 4));
        assert_eq!(picks, Selection::decode(n, bytes[2], raw).unwrap());
        assert_eq!(
            (0..=n)
                .filter(|&i| picks.includes(i))
                .map(|i| i as i64)
                .collect::<Vec<_>>(),
            ids
        );
        bytes[2]
    }

    #[test]
    fn all_small_subsequences_and_sparse_dense_extremes() {
        for n in 1..=12 {
            for bits in 1..(1 << n) {
                let ids = (0..n)
                    .filter(|i| bits & (1 << i) != 0)
                    .map(|i| i as i64)
                    .collect::<Vec<_>>();
                assert_eq!(round(n, &ids), 0);
            }
        }
        assert_eq!(round(1024, &[0, 512, 1023]), 1);
        assert_eq!(round(1024, &(7..1024).collect::<Vec<_>>()), 2);
        assert_eq!(round(1024, &(1..1024).step_by(2).collect::<Vec<_>>()), 0);
        assert_eq!(round(32, &[0, 31]), 0);
        assert_eq!(round(33, &[0, 1]), 1);
        assert_eq!(round(33, &[0, 1, 2]), 2);
        assert_eq!(round(17, &[16]), 1);
    }

    #[test]
    fn nonminimal_duplicate_unsorted_and_out_of_domain_are_rejected() {
        for ids in [
            vec![],
            vec![0, 0],
            vec![5, 2],
            vec![3, -1, 4],
            vec![-9],
            vec![8],
            vec![-1, 7],
            vec![i64::MIN],
            vec![i64::MAX],
        ] {
            assert!(Selection::new(8, &ids).is_err());
        }
        for (n, code, v) in [
            (0, 0, vec![1]),
            (1025, 0, vec![1]),
            (7, 0, vec![128]),
            (8, 0, vec![0]),
            (8, 1, vec![0, 0]),
            (1024, 1, vec![0]),
            (1024, 1, vec![2, 0, 2, 0]),
            (1024, 1, vec![3, 0, 1, 0]),
            (1024, 1, vec![0, 4]),
            (1024, 1, vec![1, 0, 2, 0, 3, 0]),
            (1024, 2, vec![0, 0, 0, 0]),
            (1024, 2, vec![0, 0, 4, 0, 4, 0, 4, 0]),
            (1024, 2, vec![0, 0, 4, 0, 3, 0, 4, 0]),
            (1024, 2, vec![255, 3, 2, 0]),
            (1024, 2, vec![0, 0, 1, 0]),
            (1024, 3, vec![0, 0]),
        ] {
            assert!(Selection::decode(n, code, &v).is_err(), "{n} {code} {v:?}");
        }
    }
}
