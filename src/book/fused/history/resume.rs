use super::super::{Prepared, matrix, snapshot};
use super::{History, POSITIONS, R, Revision, Value, events, json, phase, post, windows};
use crate::book::phase::batch::runs;

pub const OP: u8 = 129;
const HEADER: usize = 34;

pub(super) fn compact(map: &[u8], out: &mut Vec<u8>) {
    let packed = runs::pack(map);
    let map = packed.as_deref().unwrap_or(map);
    out.extend(((map.len() - HEADER + 1) as u16).to_le_bytes());
    out.push(map[0]);
    out.extend(&map[HEADER..]);
}

pub(super) fn program(op: u8, tokens: &[u8], out: &mut Vec<u8>) {
    out.extend(((tokens.len() + 1) as u16).to_le_bytes());
    out.push(op);
    out.extend_from_slice(tokens);
}

pub(super) enum Source<'a> {
    Legacy(runs::Tape<'a>),
    Tokens(&'a [u8]),
}

impl Source<'_> {
    pub(super) fn header(&self) -> (u8, u16) {
        match self {
            Self::Legacy(t) => (windows::OP, t.size()),
            Self::Tokens(data) => (windows::PROGRAM, data.len() as u16),
        }
    }
    pub(super) fn feed(&self, pin: &Revision, binding: &mut post::Binding) {
        match self {
            Self::Legacy(t) => t.original(pin, |bytes| binding.extend(bytes)),
            Self::Tokens(data) => binding.extend(data),
        }
    }
}

pub(super) fn packed<'a>(
    selector: &'a [u8],
    pin: &Revision,
) -> R<Option<(Source<'a>, windows::View<'a>)>> {
    if let [windows::PROGRAM, tokens @ ..] = selector {
        let view = windows::View::Batch(runs::Tape::program(tokens)?.batch(*pin)?);
        return Ok(Some((Source::Tokens(tokens), view)));
    }
    let [runs::OP, body @ ..] = selector else {
        return Ok(None);
    };
    let tape = runs::Tape::parse(body)?;
    let plan = tape.batch(*pin)?;
    let limit = plan.limit();
    let view = windows::View::Batch(plan);
    if limit != view.view_bound() {
        return Err((31, 0));
    }
    Ok(Some((Source::Legacy(tape), view)))
}

pub(super) fn snapshot_map(raw: &[u8], out: &mut Vec<u8>) -> R<()> {
    let words = events::directory_code(snapshot::OP, raw.len())?;
    out.extend(words.to_le_bytes());
    out.extend([snapshot::OP, raw[0], raw[2]]);
    out.extend(&raw[phase::HEAD..]);
    Ok(())
}

pub(super) fn width(width: usize, tail: &[u8]) -> R<usize> {
    if width != 0 && tail.first() == Some(&snapshot::OP) {
        Ok(3 + snapshot::payload(width)?)
    } else {
        Ok(width)
    }
}

pub(super) fn restore(selector: &[u8], pin: &Revision, buf: &mut Vec<u8>) -> R<u8> {
    if let [snapshot::OP, code, mask, rest @ ..] = selector {
        buf.clear();
        buf.extend([*code, 1, *mask]);
        buf.extend(pin);
        buf.extend(rest);
        Ok(snapshot::OP)
    } else if let [matrix::OP, rest @ ..] = selector {
        buf.clear();
        buf.extend_from_slice(rest);
        Ok(matrix::OP)
    } else if let [code @ (126 | 127), rest @ ..] = selector {
        if rest.len() + HEADER > phase::batch::MAX_FRAME {
            return Err((4, 0));
        }
        buf.clear();
        buf.extend([*code, 1]);
        buf.extend(pin);
        buf.extend(rest);
        Ok(windows::OP)
    } else {
        phase::restore(selector, pin, buf)?;
        Ok(events::OP)
    }
}

pub(super) fn alias(previous: &[u8], selector: &[u8]) -> bool {
    match (previous, selector) {
        ([127, raw @ ..], [runs::OP, body @ ..]) | ([runs::OP, body @ ..], [127, raw @ ..]) => {
            runs::Tape::parse(body).is_ok_and(|t| t.matches(raw))
        }
        _ => false,
    }
}

#[derive(Default)]
pub(super) struct Budget {
    pub total: usize,
    pub mixed: bool,
    classic: usize,
    step: Option<(u8, usize, u8, [u16; 2])>,
}

impl Budget {
    pub fn select(&mut self, selector: &[u8], buf: &mut Vec<u8>) -> R<()> {
        let pin = [0; 32];
        if let Some((_, view)) = packed(selector, &pin)? {
            self.step = Some((windows::OP, view.positions(), 1, view.bounds()));
            return Ok(());
        }
        let op = restore(selector, &pin, buf)?;
        let (n, mask, bounds) = if op == snapshot::OP {
            let view = snapshot::View::open(buf, &pin)?;
            (view.reads(), view.mask(), view.bounds())
        } else if op == matrix::OP {
            let view = phase::matrix::Matrix::embedded(buf, pin)?;
            (view.positions(), 1, view.bounds())
        } else if op == windows::OP {
            let view = windows::View::open(buf, &pin)?;
            (view.shape()[0], 1, view.bounds())
        } else {
            let query = phase::Plan::embedded(buf, &pin)?;
            (query.shape()[0], selector[0], query.bounds())
        };
        self.step = Some((op, n, mask, bounds));
        Ok(())
    }

    pub fn account(&mut self, i: usize) -> R<(u8, [u16; 2])> {
        let (op, n, mask, bounds) = self.step.ok_or((27, i))?;
        self.total += n;
        if matches!(op, windows::OP | matrix::OP | snapshot::OP) {
            self.mixed = true;
        } else {
            self.classic += n;
        }
        if self.classic > POSITIONS || self.total > phase::sweep::MAX_READS {
            return Err((4, i));
        }
        Ok((mask, bounds))
    }
}

impl Prepared {
    pub(in crate::book::fused) fn replay_bytes(
        &self,
        start: u64,
        approved: &Revision,
    ) -> R<(Value, Vec<u8>)> {
        let ticket = self.recovery(start, approved)?;
        let dir = events::directory_len(
            self.bytes[0],
            u16::from_le_bytes([self.bytes[2], self.bytes[3]]),
        )?;
        let map = &self.bytes[4..4 + dir];
        let mut bytes = Vec::with_capacity(14 + dir);
        bytes.extend([super::OP, 1, 1, 0]);
        bytes.extend((start as u32).to_le_bytes());
        bytes.extend(((self.bytes.len() - 4 - dir) as u32).to_le_bytes());
        if self.bytes[0] == snapshot::OP {
            snapshot_map(map, &mut bytes)?;
        } else if matches!(self.bytes[0], windows::PROGRAM | matrix::OP) {
            program(self.bytes[0], map, &mut bytes);
        } else if self.bytes[0] == windows::OP {
            compact(map, &mut bytes);
        } else {
            phase::compact(map, &mut bytes);
        }
        Ok((ticket, bytes))
    }

    pub fn resume(&self, start: u64, approved: &Revision, cap: u64) -> R<Value> {
        let (ticket, bytes) = self.replay_bytes(start, approved)?;
        let key = &ticket[2];
        let history = History::open(&bytes, &post::revision(key)?)?;
        let read = history.reply(key, &bytes, cap);
        Ok(json!([
            64,
            OP,
            ticket,
            read,
            history.window_positions(),
            false
        ]))
    }
}
