use super::{Digest, R, Value, events, fused, json, matrix, post, snapshot, windows};
use sha2::{Digest as _, Sha256};
use std::io::{BufRead, Read, Write};

pub const OP: u8 = 149;
pub const MAX_BEFORE: usize = 1 << 20;
pub const MAX_ROWS: usize = 1 << 14;
pub const MAX_REPLY: usize = fused::history::OUTPUT;
pub const MAX_HEADER: usize = 256;

fn decimal(s: &str, max: usize) -> R<usize> {
    s.parse::<usize>()
        .ok()
        .filter(|&n| n <= max && s == n.to_string())
        .ok_or((18, 0))
}

fn route(n: u8) -> R<u8> {
    match n {
        events::OP | windows::OP | windows::PROGRAM | matrix::OP | snapshot::OP => Ok(n),
        _ => Err((27, 2)),
    }
}

pub struct Forecast {
    op: u8,
    before: String,
    cap: usize,
    record: bool,
}

impl Forecast {
    pub fn read(n: &str, cap: &str, op: &str, input: impl Read) -> R<Self> {
        let op = route(decimal(op, 255)? as u8)?;
        let cap = decimal(cap, MAX_REPLY)?;
        let n = decimal(n, MAX_BEFORE)?;
        let mut before = String::with_capacity(n);
        input
            .take(n as u64)
            .read_to_string(&mut before)
            .map_err(|_| (11, 0))?;
        if before.len() != n || n != 0 && !before.ends_with('\n') {
            return Err((25, 0));
        }
        Ok(Self {
            op,
            before,
            cap,
            record: false,
        })
    }

    pub fn record(n: &str, op: &str, input: impl Read) -> R<Self> {
        let mut trial = Self::read(n, "0", op, input)?;
        trial.record = true;
        Ok(trial)
    }

    pub fn route(&self) -> u8 {
        self.op
    }
    pub fn before(&self) -> &str {
        &self.before
    }

    pub fn bind(&self, pin: &Digest, suffix: &str) -> R<Digest> {
        let mut state = Sha256::new();
        state.update(self.before.as_bytes());
        if state.clone().finalize().as_slice() != pin {
            return Err((19, 0));
        }
        prefix_rows(&self.before)?;
        state.update(suffix.as_bytes());
        Ok(state.finalize().into())
    }

    pub fn emit(
        self,
        seal: &Digest,
        after: &Digest,
        ack: &str,
        view: &[u8],
        mut out: impl Write,
    ) -> R<()> {
        let header = Header::predict(self.op, seal, *after, ack.as_bytes(), view, self.cap)?;
        if self.record {
            return out
                .write_all(&header.pack(executable_digest()?))
                .and_then(|_| out.flush())
                .map_err(|_| (11, 0));
        }
        let header = json!([
            64,
            OP,
            self.op,
            hex::encode(seal),
            hex::encode(after),
            header.len,
            hex::encode(header.hash),
            false
        ]);
        let line = header.to_string();
        if line.len() > MAX_HEADER {
            return Err((4, 0));
        }
        writeln!(out, "{line}").map_err(|_| (11, 0))?;
        if self.cap != 0 {
            writeln!(out, "{ack}")
                .and_then(|_| out.write_all(view))
                .map_err(|_| (11, 0))?;
        }
        out.flush().map_err(|_| (11, 0))
    }
}

fn observe(mut input: impl BufRead) -> R<(usize, Digest)> {
    let mut sum = Sha256::new();
    let mut n = 0;
    loop {
        let buf = input.fill_buf().map_err(|_| (11, 1))?;
        if buf.is_empty() {
            break;
        }
        let len = buf.len();
        if len > MAX_REPLY - n {
            return Err((4, 1));
        }
        sum.update(buf);
        n += len;
        input.consume(len);
    }
    Ok((n, sum.finalize().into()))
}

pub fn compare(words: &[String], mut input: impl BufRead) -> R<Value> {
    let [op, seal, after] = words else {
        return Err((27, 0));
    };
    let op = route(decimal(op, 255)? as u8)?;
    let seal = post::revision(&json!(seal))?;
    let after = post::revision(&json!(after))?;
    let header = snapshot::stage::line(&mut input, MAX_HEADER, 0)?;
    let expected = Header::parse(&header)?;
    let (n, hash) = observe(input)?;
    let mask = expected.diff(op, &seal, &after, n, &hash);
    Ok(json!([64, OP, mask == 0, mask, false]))
}

pub(in crate::book) struct Header {
    op: u8,
    seal: Digest,
    after: Digest,
    len: usize,
    hash: Digest,
}

pub const RECORD: u8 = 151;
pub const RECORD_BYTES: usize = 135;

pub fn executable_digest() -> R<[u8; 32]> {
    let mut file = std::env::current_exe()
        .and_then(std::fs::File::open)
        .map_err(|_| (11, 0))?;
    let mut hash = Sha256::new();
    let mut buf = [0; 16384];
    loop {
        let n = file.read(&mut buf).map_err(|_| (11, 0))?;
        if n == 0 {
            return Ok(hash.finalize().into());
        }
        hash.update(&buf[..n]);
    }
}

pub(in crate::book) fn prefix_rows(text: &str) -> R<usize> {
    if !text.is_empty() && !text.ends_with('\n') {
        return Err((25, 0));
    }
    let mut n = 0;
    for row in text.split_terminator('\n') {
        if n >= MAX_ROWS || crate::target::statement_id(row.as_bytes()).is_none() {
            return Err((18, n + 1));
        }
        n += 1;
    }
    Ok(n)
}

impl Header {
    pub(in crate::book) fn predict(
        op: u8,
        seal: &Digest,
        after: Digest,
        ack: &[u8],
        view: &[u8],
        cap: usize,
    ) -> R<Self> {
        let len = ack
            .len()
            .checked_add(1)
            .and_then(|x| x.checked_add(view.len()))
            .ok_or((4, 0))?;
        if len > MAX_REPLY || cap != 0 && len > cap {
            return Err((4, 0));
        }
        let hash = Sha256::new()
            .chain_update(ack)
            .chain_update(b"\n")
            .chain_update(view)
            .finalize()
            .into();
        Ok(Self {
            op,
            seal: *seal,
            after,
            len,
            hash,
        })
    }
    pub(in crate::book) fn len(&self) -> usize {
        self.len
    }
    pub(in crate::book) fn observation(self) -> (Digest, usize, Digest) {
        (self.after, self.len, self.hash)
    }
    pub(in crate::book) fn pack(&self, image: Digest) -> [u8; RECORD_BYTES] {
        let mut buf = [0; RECORD_BYTES];
        buf[..3].copy_from_slice(&[RECORD, 1, self.op]);
        buf[3..35].copy_from_slice(&image);
        buf[35..67].copy_from_slice(&self.seal);
        buf[67..99].copy_from_slice(&self.after);
        buf[99..103].copy_from_slice(&(self.len as u32).to_le_bytes());
        buf[103..].copy_from_slice(&self.hash);
        buf
    }

    pub(in crate::book) fn unpack(buf: &[u8; RECORD_BYTES], image: &Digest) -> R<Self> {
        if buf[..2] != [RECORD, 1] {
            return Err((9, 0));
        }
        if &buf[3..35] != image || image == &[0; 32] {
            return Err((31, 1));
        }
        let len = u32::from_le_bytes(buf[99..103].try_into().unwrap()) as usize;
        if !(1..=MAX_REPLY).contains(&len) {
            return Err((4, 0));
        }
        Ok(Self {
            op: route(buf[2])?,
            seal: buf[35..67].try_into().unwrap(),
            after: buf[67..99].try_into().unwrap(),
            len,
            hash: buf[103..].try_into().unwrap(),
        })
    }

    pub(in crate::book) fn parse(header: &[Value]) -> R<Self> {
        let [family, mode, opcode, tag, post_rev, size, hash, simulated] = header else {
            return Err((27, 1));
        };
        if family != 64 || mode != OP || simulated != false {
            return Err((27, 1));
        }
        let predicted = route(
            opcode
                .as_u64()
                .and_then(|n| u8::try_from(n).ok())
                .ok_or((27, 2))?,
        )?;
        let n = size
            .as_u64()
            .filter(|&n| (1..=MAX_REPLY as u64).contains(&n))
            .ok_or((4, 0))?;
        let tag = post::revision(tag)?;
        let post_rev = post::revision(post_rev)?;
        let hash = post::revision(hash)?;
        Ok(Self {
            op: predicted,
            seal: tag,
            after: post_rev,
            len: n as usize,
            hash,
        })
    }

    pub(in crate::book) fn diff(
        &self,
        op: u8,
        seal: &Digest,
        after: &Digest,
        n: usize,
        hash: &Digest,
    ) -> u8 {
        u8::from(op != self.op)
            | u8::from(*seal != self.seal) << 1
            | u8::from(*after != self.after) << 2
            | u8::from(n != self.len) << 3
            | u8::from(*hash != self.hash) << 4
    }
}
