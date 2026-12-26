use super::*;
use serde::{
    Serialize, Serializer,
    ser::{Error, SerializeSeq},
};
use std::io::{Read, Write};
use wtn_zyme::book::{Book, MAX_EVENTS, tape::Tape};

type Publication = (Revision, u64, u64, Book<64, true>);

struct Rows<'a>(Book<64, true>, &'a [Event]);

impl Serialize for Rows<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut book = self.0.clone();
        let mut rows = s.serialize_seq(Some(self.1.len()))?;
        for &event in self.1 {
            let row = book.apply(event).map_err(|e| S::Error::custom(e.0))?;
            rows.serialize_element(&row)?;
        }
        rows.end()
    }
}

impl Host {
    pub fn publish<'a>(&mut self, req: &'a Request) -> R<Option<impl Serialize + use<'a>>> {
        if !matches!(req.mode, 1 | 3)
            || req.extended
            || !self.scope.writable()
            || !req.events.iter().any(|&e| e[0] >= 2 && valid(e, false))
        {
            return Ok(None);
        }
        let Some((rev, debit, count, initial)) =
            self.prepare(req.mode, req.expected, req.events.iter().copied())?
        else {
            return Ok(None);
        };
        Ok(Some((
            req.mode,
            rev,
            self.scope.remaining,
            self.scope.writes,
            debit,
            count,
            Rows(initial, &req.events),
        )))
    }

    fn prepare(
        &mut self,
        mode: u8,
        expected: Option<Revision>,
        events: impl ExactSizeIterator<Item = Event> + Clone,
    ) -> R<Option<Publication>> {
        for (i, e) in events.clone().enumerate() {
            if valid(e, false) {
                self.scope.permit(e, mode, i)?;
            }
        }
        if mode != 0 && self.uncertain {
            return Err((21, 0));
        }
        let (guard, _) = self.lock(mode != 0)?;
        let store = self
            .reader
            .get_or_insert_with(|| Box::new(projection::store(&self.file)));
        let Ok((doc, version)) = store.read_versioned() else {
            self.reader = None;
            return Ok(None);
        };
        if mode != 0 && events.len() > MAX_EVENTS - doc.book.len() {
            return Ok(None);
        }
        let mut rev = revision(&version)?;
        if mode == 0 {
            return Ok(Some((rev, 0, 0, doc.book.clone())));
        }
        if Some(rev) != expected {
            return Err((19, 0));
        }
        drop(guard);
        let mut stage = doc.book.clone();
        let mut debit = 0;
        let mut count = 0;
        let mut text = String::new();
        if mode == 3 {
            text.reserve_exact(events.len() * 16);
        }
        for (i, e) in events.enumerate() {
            if stage.apply(e)?[0] == 0 || e[0] < 2 {
                continue;
            }
            debit += e[3];
            count += 1;
            if debit > self.scope.remaining || count > self.scope.writes {
                return Err((18, i));
            }
            if mode == 3 {
                statement(&mut text, e).ok_or((27, i))?;
                text.push('\n');
            }
        }
        let expected = (doc.book.len() + count as usize, stage.audit(1));
        drop(stage);
        let initial = doc.book.clone();
        if !text.is_empty() {
            if identity(&self.file)? != self.identity {
                return Err((18, 0));
            }
            self.uncertain = true;
            let (next, actual) = match store
                .add_at_with(&text, &version, |doc| (doc.book.len(), doc.book.audit(1)))
            {
                Ok(result) => result,
                Err(e) if e.starts_with("ledger_changed:") => {
                    self.uncertain = false;
                    return Err((19, 0));
                }
                Err(_) => return Err((21, 0)),
            };
            if actual != expected {
                return Err((21, 0));
            }
            rev = revision(&next).map_err(|_| (21, 0))?;
            self.scope.remaining -= debit;
            self.scope.writes -= count;
            self.staged = None;
            self.uncertain = false;
        }
        Ok(Some((rev, debit, count, initial)))
    }

    pub fn tape(&mut self, input: impl Read, mut out: impl Write) -> R<()> {
        let mut data = Vec::new();
        input
            .take((Tape::MAX_BYTES + 34) as u64)
            .read_to_end(&mut data)
            .map_err(|_| (11, 0))?;
        let (&mode, body) = data.split_first().ok_or((9, 0))?;
        let (expected, data) = match mode {
            0 => (None, body),
            1 | 3 if self.scope.writable() => {
                let (rev, tail) = body.split_first_chunk::<32>().ok_or((9, 1))?;
                (Some(*rev), tail)
            }
            1 | 3 => return Err((18, 0)),
            _ => return Err((12, 0)),
        };
        let tape = Tape::parse(data)?;
        let (rev, debit, count, initial) = self
            .prepare(mode, expected, tape.events())?
            .ok_or((26, 0))?;
        let uncertain = mode == 3 && count != 0;
        let io = if uncertain { (21, 0) } else { (11, 0) };
        out.write_all(&rev).map_err(|_| io)?;
        for v in [self.scope.remaining, self.scope.writes, debit, count] {
            out.write_all(&v.to_le_bytes()).map_err(|_| io)?;
        }
        tape.write(initial, mode == 0, &mut out)
            .map_err(|e| if uncertain { io } else { e })?;
        out.flush().map_err(|_| io)
    }
}
