use super::*;
use serde::{Serialize, Serializer};
use wtn_zyme::book::Book;

enum View<'a> {
    Book(&'a Book<64, true>),
    Native(&'a Ledger),
}

struct Rows<'a>(&'a Request, View<'a>);

impl Serialize for Rows<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(self.0.events.iter().map(|&e| match self.1 {
            View::Book(book) => book.observe(e),
            View::Native(doc) => row(doc, e, self.0.extended),
        }))
    }
}

impl Host {
    pub fn snapshot<'a>(&'a mut self, req: &'a Request) -> R<impl Serialize + 'a> {
        if req.mode != 0 || req.expected.is_some() {
            return Err((27, 0));
        }
        self.scope.authorize(req)?;
        let (_guard, _) = self.lock(false)?;
        let view = if (!self.scope.writable() || self.reader.is_some())
            && !req.extended
            && !req.events.is_empty()
        {
            let store = self
                .reader
                .get_or_insert_with(|| Box::new(projection::store(&self.file)));
            store
                .read_versioned()
                .ok()
                .map(|(doc, rev)| (View::Book(&doc.book), rev))
        } else {
            None
        };
        let (view, version) = match view {
            Some(pair) => pair,
            None => {
                let (doc, rev) = self.store.read_versioned().map_err(|_| (10, 0))?;
                (View::Native(doc), rev)
            }
        };
        Ok((
            0,
            revision(&version)?,
            self.scope.remaining,
            self.scope.writes,
            0,
            0,
            Rows(req, view),
        ))
    }
}
