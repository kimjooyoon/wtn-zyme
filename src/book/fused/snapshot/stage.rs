use super::{OP, PREPARE, R, Value, events, json, lower, post, source};
use crate::book::fused::{Prepared, history};
use sha2::{Digest, Sha256};
use std::io::{BufRead, Read, Write};

pub const OP_STAGE: u8 = 144;
pub const MAX_GRANT: usize = 256;

pub(in crate::book) fn line(input: &mut impl BufRead, limit: usize, step: usize) -> R<Vec<Value>> {
    let mut buf = Vec::new();
    input
        .take(limit as u64 + 1)
        .read_until(b'\n', &mut buf)
        .map_err(|_| (11, step))?;
    let bytes = buf.strip_suffix(b"\n").ok_or((25, step))?;
    serde_json::from_slice(bytes).map_err(|_| (13, step))
}

enum ReadPlan {
    Overlay(history::resume::Staged),
    Separate(Prepared, Vec<u8>),
}

pub(in crate::book) struct Pending {
    read: ReadPlan,
    key: [u8; 32],
}

struct Acknowledgement {
    draft: Prepared,
    key: [u8; 32],
    saved: [u8; 32],
}

fn prepare(input: &mut impl BufRead) -> R<(Value, Pending, u64)> {
    let req = line(input, crate::LIMIT, 0)?;
    let [mode, op, pin, key, src, params, body, offset, digest, cap] = req.as_slice() else {
        return Err((27, 0));
    };
    if mode != 64 || op != PREPARE || cap != 0 {
        return Err((27, 0));
    }
    let (draft, start, approved, _) = if let Some(n) = body.as_u64() {
        let start = offset.as_u64().ok_or((27, 7))?;
        let approved = post::revision(digest)?;
        let directory = source::directory(&post::revision(pin)?, input, n)?;
        let draft = events::compile(
            pin,
            key,
            src,
            params,
            events::Selector::Directory(directory),
            body,
        )?;
        (draft, start, approved, 0)
    } else {
        lower(&req[1..])?
    };
    let head = draft.header();
    let (resume, read) = history::resume::Staged::new(draft, start, &approved)?;
    let key = post::revision(&resume[2][2])?;
    let quote = json!([64, PREPARE, head, resume, false]);
    Ok((
        quote,
        Pending {
            read: ReadPlan::Overlay(read),
            key,
        },
        start,
    ))
}

impl Pending {
    pub(in crate::book) fn bind(draft: Prepared, start: u64, approved: &[u8; 32]) -> R<Self> {
        if draft.bytes.first() == Some(&OP) {
            let (resume, read) = history::resume::Staged::new(draft, start, approved)?;
            return Ok(Self {
                key: post::revision(&resume[2][2])?,
                read: ReadPlan::Overlay(read),
            });
        }
        let (ticket, bytes) = draft.replay_bytes(start, approved)?;
        let key = post::revision(&ticket[2])?;
        history::History::open(&bytes, &key)?;
        Ok(Self {
            key,
            read: ReadPlan::Separate(draft, bytes),
        })
    }

    fn bytes(&self) -> &[u8] {
        match &self.read {
            ReadPlan::Overlay(o) => o.bytes(),
            ReadPlan::Separate(_, bytes) => bytes,
        }
    }

    pub(in crate::book) fn binding(&self) -> (String, usize) {
        (hex::encode(self.key), self.bytes().len())
    }

    fn release(self, grant: &[Value], out: &mut impl Write) -> R<Acknowledgement> {
        let [code, key, cap] = grant else {
            return Err((27, 1));
        };
        if code != history::OP || post::revision(key)? != self.key {
            return Err((31, 1));
        }
        let read = self.bytes();
        if cap.as_u64().ok_or((27, 1))? < read.len() as u64 {
            return Err((4, read.len()));
        }
        let saved = Sha256::digest(read).into();
        out.write_all(read)
            .and_then(|_| out.flush())
            .map_err(|_| (11, 1))?;
        Ok(Acknowledgement {
            draft: match self.read {
                ReadPlan::Overlay(o) => o.restore()?,
                ReadPlan::Separate(draft, _) => draft,
            },
            key: self.key,
            saved,
        })
    }
}

impl Acknowledgement {
    fn release(self, grant: &[Value]) -> R<Vec<u8>> {
        let [code, seal, cap, key, saved] = grant else {
            return Err((27, 2));
        };
        if code != self.draft.bytes[0]
            || post::revision(key)? != self.key
            || post::revision(saved)? != self.saved
        {
            return Err((31, 2));
        }
        let max = cap.as_u64().ok_or((27, 2))?;
        self.draft.release(
            &post::revision(seal)?,
            usize::try_from(max).map_err(|_| (27, 2))?,
        )
    }
}

fn issue(
    mut input: impl BufRead,
    mut out: impl Write,
    expected: Option<&[u8; 32]>,
) -> R<(Vec<u8>, u64)> {
    let (quote, pending, start) = prepare(&mut input)?;
    if expected.is_some_and(|key| *key != pending.key) {
        return Err((31, 0));
    }
    writeln!(out, "{quote}")
        .and_then(|_| out.flush())
        .map_err(|_| (11, 0))?;
    drop(quote);
    Ok((finish(input, out, pending)?, start))
}

pub(in crate::book) fn finish(
    mut input: impl BufRead,
    mut out: impl Write,
    pending: Pending,
) -> R<Vec<u8>> {
    let ack = pending.release(&line(&mut input, MAX_GRANT, 1)?, &mut out)?;
    let grant = line(&mut input, MAX_GRANT, 2)?;
    if !input.fill_buf().map_err(|_| (11, 2))?.is_empty() {
        return Err((25, 2));
    }
    let frame = ack.release(&grant)?;
    out.write_all(&frame)
        .and_then(|_| out.flush())
        .map_err(|_| (11, 2))?;
    Ok(frame)
}

pub fn serve(input: impl BufRead, out: impl Write) -> R<()> {
    issue(input, out, None).map(drop)
}

pub fn approved(input: impl BufRead, out: impl Write, ticket: &[u8; 32]) -> R<(Vec<u8>, u64)> {
    issue(input, out, Some(ticket))
}
