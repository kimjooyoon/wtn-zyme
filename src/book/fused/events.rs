use super::{Prepared, R, Value, phase, post, snapshot, windows};
use crate::{agent::Reply, target};
use sha2::{Digest, Sha256};

pub const OP: u8 = 114;
pub const MAX_ROWS: usize = 4096;
pub const MAX_BYTES: usize = 1 << 20;
pub const MAX_FRAME: usize = 4 + phase::MAX_FRAME + MAX_BYTES;

impl Prepared {
    pub(in crate::book) fn review_parts(&self) -> (&[u8], &[u8; 32], &[u8; 32]) {
        (&self.bytes, &self.pin, &self.tag)
    }

    pub(in crate::book) fn into_program(mut self, tokens: &[u8], seal: [u8; 32]) -> R<Self> {
        let [windows::OP, 1, lo, hi, ..] = self.bytes.as_slice() else {
            return Err((27, 1));
        };
        let old = usize::from(u16::from_le_bytes([*lo, *hi]));
        if tokens.len() > old || old + 4 >= self.bytes.len() {
            return Err((31, 1));
        }
        let head = directory_code(windows::PROGRAM, tokens.len())?.to_le_bytes();
        let start = tokens.len() + 4;
        self.bytes.copy_within(4 + old.., start);
        self.bytes.truncate(self.bytes.len() - old + tokens.len());
        self.bytes[..4].copy_from_slice(&[windows::PROGRAM, 1, head[0], head[1]]);
        self.bytes[4..start].copy_from_slice(tokens);
        self.windows.as_mut().ok_or((31, 1))?[0] = windows::PROGRAM.into();
        self.tag = seal;
        Ok(self)
    }
}

pub struct Batch<'a, Q = phase::Plan<'a>> {
    pub reads: Q,
    pub statements: &'a str,
    pub count: usize,
    pub verbs: u64,
    pub mask: u8,
}

pub(super) fn inspect(data: &[u8]) -> R<(usize, u64)> {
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

impl<'a, Q> Batch<'a, Q> {
    pub fn required_reads(&self) -> u8 {
        let detailed = self.count == 1 && self.verbs & ((1 << 15) | (1 << 16)) != 0;
        self.mask | (u8::from(detailed) << 3)
    }

    pub(super) fn parse(
        frame: &'a [u8],
        revision: &[u8; 32],
        seal: &[u8; 32],
        approved: &[u8; 32],
        op: u8,
        max: usize,
        decode: impl FnOnce(&'a [u8]) -> R<(Q, u8)>,
    ) -> R<Self> {
        let [mode, 1, lo, hi, body @ ..] = frame else {
            return Err((9, 0));
        };
        if *mode != op {
            return Err((9, 0));
        }
        if frame.len() > max {
            return Err((4, 0));
        }
        let width = directory_len(op, u16::from_le_bytes([*lo, *hi]))?;
        let (map, data) = body.split_at_checked(width).ok_or((25, 0))?;
        if post::seal(op, revision, frame) != *seal {
            return Err((31, 0));
        }
        if Sha256::digest(data).as_slice() != approved {
            return Err((18, 0));
        }
        let (reads, mask) = decode(map)?;
        let (count, verbs) = inspect(data)?;
        Ok(Self {
            reads,
            statements: std::str::from_utf8(data).map_err(|_| (27, 0))?,
            count,
            verbs,
            mask,
        })
    }
}

impl<'a> Batch<'a> {
    pub fn open(
        frame: &'a [u8],
        revision: &[u8; 32],
        seal: &[u8; 32],
        approved: &[u8; 32],
    ) -> R<Self> {
        Self::parse(frame, revision, seal, approved, OP, MAX_FRAME, |map| {
            Ok((phase::Plan::embedded(map, revision)?, map[2]))
        })
    }
}

pub(super) fn directory_len(op: u8, width: u16) -> R<usize> {
    let width = usize::from(width);
    if op == snapshot::OP {
        snapshot::payload(width).map(|n| phase::HEAD + n)
    } else {
        Ok(width)
    }
}

pub(super) fn directory_code(op: u8, len: usize) -> R<u16> {
    let width = if op == snapshot::OP {
        let n = len.checked_sub(phase::HEAD).ok_or((4, 0))?;
        if n % 2 != 0 {
            return Err((4, 0));
        }
        n / 2
    } else {
        len
    };
    let code = u16::try_from(width).map_err(|_| (4, 0))?;
    if directory_len(op, code)? != len {
        return Err((4, 0));
    }
    Ok(code)
}

pub(super) enum Selector<'a> {
    Phases(&'a Value),
    Windows,
    Program,
    Matrix,
    Snapshot,
    Directory(Vec<u8>),
}

pub(super) fn compile(
    rev: &Value,
    key: &Value,
    src: &Value,
    input: &Value,
    selector: Selector<'_>,
    spans: &Value,
) -> R<Prepared> {
    let pin = post::revision(rev)?;
    if src[0] != 2 {
        return Err((27, 4));
    }
    let (op, map, [positions, visits], windows) = match selector {
        Selector::Phases(mask) => {
            let map = phase::encode(&pin, mask, spans)?;
            let shape = phase::Plan::embedded(&map, &pin)?.shape();
            (OP, map, shape, None)
        }
        Selector::Windows => {
            let map = phase::batch::poststate(pin, spans)?;
            (windows::OP, map.frame, map.shape, Some(map.info))
        }
        source @ (Selector::Snapshot | Selector::Directory(_)) => {
            let map = if let Selector::Directory(raw) = source {
                raw
            } else {
                snapshot::directory(&pin, spans)?
            };
            let view = snapshot::View::open(&map, &pin)?;
            let [lo, hi] = view.bounds();
            let info = [u16::from(map[0]), u16::from(map[2]), lo, hi];
            let shape = [view.reads(), view.visits()];
            (snapshot::OP, map, shape, Some(info))
        }
        Selector::Matrix => {
            let directory = phase::matrix::directory(&pin, spans)?;
            let view = phase::matrix::Matrix::embedded(&directory, pin)?;
            let [lo, hi] = view.bounds();
            let op = super::matrix::OP;
            let info = [u16::from(op), view.row_count() as u16, lo, hi];
            let shape = [view.positions(), view.base_len()];
            (op, directory, shape, Some(info))
        }
        Selector::Program => {
            let tokens = phase::batch::runs::directory(spans)?;
            let view =
                windows::View::Batch(phase::batch::runs::Tape::program(&tokens)?.batch(pin)?);
            let [lo, hi] = view.bounds();
            let info = [u16::from(windows::PROGRAM), view.rows() as u16, lo, hi];
            let shape = view.shape();
            (windows::PROGRAM, tokens, shape, Some(info))
        }
    };
    let Reply::Events(mut data, rows) = target::lower(src, Some((key, input)))? else {
        return Err((27, 4));
    };
    let (n, verbs) = inspect(&data)?;
    if n != rows.len() {
        return Err((25, n));
    }
    let prefix = map.len() + 4;
    let len = data.len();
    let width = directory_code(op, map.len())?.to_le_bytes();
    if op == snapshot::OP && map.len() > len {
        let mut buf = map;
        buf.reserve_exact(4 + len);
        buf.resize(prefix, 0);
        buf.copy_within(..prefix - 4, 4);
        buf.extend_from_slice(&data);
        data = buf;
    } else {
        data.resize(prefix + len, 0);
        data.copy_within(..len, prefix);
        data[4..prefix].copy_from_slice(&map);
    }
    data[..2].copy_from_slice(&[op, 1]);
    data[2..4].copy_from_slice(&width);
    Ok(Prepared {
        tag: post::seal(op, &pin, &data),
        bytes: data,
        pin,
        counts: [n as u64, verbs, positions as u64, visits as u64],
        windows,
    })
}
