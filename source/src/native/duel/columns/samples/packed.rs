use super::{PAIRS, Result, Row, delta};

const DIRECTORY: usize = 33;
const HEADER: usize = DIRECTORY + 2 * PAIRS;
const _: () = assert!(HEADER + PAIRS * 34 <= u16::MAX as usize);

pub(super) struct Pairs(Box<[u8]>);

fn width(x: u64) -> usize {
    8 - (x.leading_zeros() as usize) / 8
}

impl Pairs {
    pub(super) fn build(rows: &[Row]) -> Result<Self> {
        let (unit, low) = delta::parameters(rows)?;
        let shift = unit.trailing_zeros();
        let delta = |row: &Row, j: usize| (row[j + 2] - low[j]) >> (shift * (j as u32 & 1));
        let mut len = HEADER + 2 * PAIRS;
        for r in rows {
            for j in 0..4 {
                len += width(delta(r, j));
            }
        }
        let mut data = vec![0u8; len].into_boxed_slice();
        data[0] = shift as u8;
        for (j, v) in low.iter().enumerate() {
            let at = 1 + j * 8;
            data[at..at + 8].copy_from_slice(&v.to_le_bytes());
        }
        let mut pos = HEADER;
        for (i, row) in rows.iter().enumerate() {
            let at = DIRECTORY + 2 * i;
            data[at..at + 2].copy_from_slice(&(pos as u16).to_le_bytes());
            let tag = pos;
            pos += 2;
            for j in 0..4 {
                let d = delta(row, j);
                let n = width(d);
                data[tag + j / 2] |= (n as u8) << (4 * (j % 2));
                data[pos..pos + n].copy_from_slice(&d.to_le_bytes()[..n]);
                pos += n;
            }
        }
        debug_assert_eq!(pos, len);
        Ok(Self(data))
    }

    pub(super) fn at(&self, i: usize) -> Option<Row> {
        if i >= PAIRS {
            return None;
        }
        let slot = DIRECTORY + 2 * i;
        let tag = u16::from_le_bytes(self.0[slot..slot + 2].try_into().ok()?) as usize;
        let mut pos = tag + 2;
        let mut row = [i as u64, (i % 2) as u64, 0, 0, 0, 0];
        for j in 0..4 {
            let bytes = usize::from((self.0[tag + j / 2] >> (4 * (j % 2))) & 15);
            let at = 1 + j * 8;
            let min = u64::from_le_bytes(self.0[at..at + 8].try_into().ok()?);
            let mut d = [0; 8];
            d[..bytes].copy_from_slice(&self.0[pos..pos + bytes]);
            let shift = self.0[0] * (j as u8 & 1);
            row[2 + j] = min.checked_add(u64::from_le_bytes(d) << shift)?;
            pos += bytes;
        }
        Some(row)
    }

    pub(super) fn matches(&self, rows: &[Row]) -> bool {
        rows.len() == PAIRS && rows.iter().enumerate().all(|(i, r)| self.at(i) == Some(*r))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn verify(rows: &[Row]) -> Result<usize> {
        let original = delta::encode(rows)?;
        let packed = Pairs::build(rows)?;
        assert!(packed.matches(&delta::decode(&original)?));
        assert!(packed.at(PAIRS).is_none() && packed.at(usize::MAX).is_none());
        assert!(packed.0.len() <= serde_json::to_vec(&original)?.len());
        Ok(packed.0.len())
    }

    #[test]
    fn packed_receipts_preserve_lanes_across_every_byte_width() -> Result<()> {
        let mut base: [Row; PAIRS] =
            std::array::from_fn(|i| [i as u64, (i % 2) as u64, 1, 4096, 1, 1]);
        assert_eq!(verify(&base)?, HEADER + 2 * PAIRS);
        for first in 0..=7 {
            for end in first..=7 {
                let mut rows = base;
                let diff = (1u64 << (first * 8)) | (0x80u64 << (end * 8));
                rows[0][2] += diff;
                rows[30][3] += diff;
                rows[13][4] += diff;
                rows[20][5] += diff;
                assert_eq!(verify(&rows)?, HEADER + 2 * PAIRS + 4 * (end + 1));
            }
        }
        base[0][2] = u64::MAX;
        base[1][3] = u64::MAX - 4095;
        base[2][4] = u64::MAX;
        base[3][5] = u64::MAX;
        verify(&base)?;
        let aligned: [Row; PAIRS] = std::array::from_fn(|i| {
            let k = i as u64;
            [
                k,
                k % 2,
                2,
                4096 * (1 + k),
                k + 3,
                u64::MAX - 4095 - 4096 * k,
            ]
        });
        verify(&aligned)?;
        for (j, bad) in [9, 1, 0, 0, 0, 0].into_iter().enumerate() {
            let mut copy = base;
            copy[0][j] = bad;
            assert!(Pairs::build(&copy).is_err());
        }
        assert!(Pairs::build(&base[1..]).is_err());
        Ok(())
    }
}
