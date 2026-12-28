use super::{Prepared, R, Value, phase, post};
use crate::{agent::Reply, target};
use sha2::{Digest, Sha256};

pub const OP: u8 = 114;
pub const MAX_ROWS: usize = 4096;
pub const MAX_BYTES: usize = 1 << 20;
pub const MAX_FRAME: usize = 4 + phase::MAX_FRAME + MAX_BYTES;

pub struct Batch<'a> {
    pub reads: phase::Plan<'a>,
    pub statements: &'a str,
    pub count: usize,
    pub verbs: u64,
    pub mask: u8,
}

fn inspect(data: &[u8]) -> R<(usize, u64)> {
    if data.len() > MAX_BYTES || data.last() != Some(&b'\n') {
        return Err((4, 0));
    }
    let mut verbs = 0;
    let mut n = 0;
    for row in data[..data.len() - 1].split(|b| *b == b'\n') {
        if n >= MAX_ROWS {
            return Err((4, n));
        }
        let id = target::statement_id(row).ok_or((27, n))?;
        verbs |= 1u64.checked_shl(id as u32).ok_or((27, n))?;
        n += 1;
    }
    Ok((n, verbs))
}

impl<'a> Batch<'a> {
    pub fn required_reads(&self) -> u8 {
        let detailed = self.count == 1 && self.verbs & ((1 << 15) | (1 << 16)) != 0;
        self.mask | (u8::from(detailed) << 3)
    }

    pub fn open(
        frame: &'a [u8],
        revision: &[u8; 32],
        seal: &[u8; 32],
        approved: &[u8; 32],
    ) -> R<Self> {
        let [OP, 1, lo, hi, body @ ..] = frame else {
            return Err((9, 0));
        };
        if frame.len() > MAX_FRAME {
            return Err((4, 0));
        }
        let width = usize::from(u16::from_le_bytes([*lo, *hi]));
        let (map, data) = body.split_at_checked(width).ok_or((25, 0))?;
        if post::seal(OP, revision, frame) != *seal {
            return Err((31, 0));
        }
        if Sha256::digest(data).as_slice() != approved {
            return Err((18, 0));
        }
        let reads = phase::Plan::embedded(map, revision)?;
        let (count, verbs) = inspect(data)?;
        Ok(Self {
            reads,
            statements: std::str::from_utf8(data).map_err(|_| (27, 0))?,
            count,
            verbs,
            mask: map[2],
        })
    }
}

pub(super) fn compile(
    rev: &Value,
    key: &Value,
    src: &Value,
    input: &Value,
    mask: &Value,
    spans: &Value,
) -> R<Prepared> {
    let pin = post::revision(rev)?;
    if src[0] != 2 {
        return Err((27, 4));
    }
    let map = phase::encode(&pin, mask, spans)?;
    let [positions, visits] = phase::Plan::embedded(&map, &pin)?.shape();
    let Reply::Events(mut data, rows) = target::lower(src, Some((key, input)))? else {
        return Err((27, 4));
    };
    let (n, verbs) = inspect(&data)?;
    if n != rows.len() {
        return Err((25, n));
    }
    let prefix = map.len() + 4;
    let len = data.len();
    data.resize(prefix + len, 0);
    data.copy_within(..len, prefix);
    data[..2].copy_from_slice(&[OP, 1]);
    data[2..4].copy_from_slice(&(map.len() as u16).to_le_bytes());
    data[4..prefix].copy_from_slice(&map);
    Ok(Prepared {
        tag: post::seal(OP, &pin, &data),
        bytes: data,
        pin,
        counts: [n as u64, verbs, positions as u64, visits as u64],
    })
}
