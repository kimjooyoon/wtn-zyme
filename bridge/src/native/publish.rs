use super::*;
use serde::{
    Serialize, Serializer,
    ser::{Error, SerializeSeq},
};
use wtn_zyme::book::{Book, MAX_EVENTS};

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
        self.scope.authorize(req)?;
        if self.uncertain {
            return Err((21, 0));
        }
        let (guard, _) = self.lock(true)?;
        let store = self
            .reader
            .get_or_insert_with(|| Box::new(projection::store(&self.file)));
        let Ok((doc, version)) = store.read_versioned() else {
            self.reader = None;
            return Ok(None);
        };
        if req.events.len() > MAX_EVENTS - doc.book.len() {
            return Ok(None);
        }
        let mut rev = revision(&version)?;
        if Some(rev) != req.expected {
            return Err((19, 0));
        }
        drop(guard);
        let mut stage = doc.book.clone();
        let mut debit = 0;
        let mut count = 0;
        let mut text = String::new();
        if req.mode == 3 {
            text.reserve_exact(req.events.len() * 16);
        }
        for (i, &e) in req.events.iter().enumerate() {
            if stage.apply(e)?[0] == 0 || e[0] < 2 {
                continue;
            }
            debit += e[3];
            count += 1;
            if debit > self.scope.remaining || count > self.scope.writes {
                return Err((18, i));
            }
            if req.mode == 3 {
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
}
