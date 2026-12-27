use super::*;
use lines::{Signer, Text};
use wtn_zyme::book::{Book, MAX_EVENTS};

pub(super) struct Projection {
    text: Text,
    pub(super) book: Book<64, true>,
}

pub(super) use wtn_zyme::book::post::input::{decode, id};

fn invalid() -> String {
    "27".to_string()
}

impl Document for Projection {
    const VALIDATES_ON_ADD: bool = true;
    const LONGEST_LINE: usize = Ledger::LONGEST_LINE;
    fn new(text: Text) -> Self {
        Self {
            text,
            book: Book::default(),
        }
    }
    fn text(&mut self) -> &mut Text {
        &mut self.text
    }
    fn check(&self, line: &str) -> Result<(), String> {
        decode(line)
            .filter(|e| self.book.accepts(*e))
            .map(|_| ())
            .ok_or_else(invalid)
    }
    fn add(&mut self, _: u64, line: &str) -> Result<(), String> {
        let e = decode(line).ok_or_else(invalid)?;
        let r = self.book.apply(e).map_err(|_| invalid())?;
        if r[0] != 1 {
            return Err(invalid());
        }
        Ok(())
    }
    fn signer<'a>(&self, line: &'a str) -> Signer<'a> {
        lines::events::signer(&deals::EVENTS, line)
    }
}

pub(super) fn store(path: &Path) -> Store<Projection> {
    Store::with_keys(path.to_str().unwrap(), path.into()).with_sync()
}
pub(super) fn load(path: &Path, extra: usize) -> Option<(Store<Projection>, String)> {
    let mut store = store(path);
    let (state, rev) = store.read_versioned().ok()?;
    if state.book.len() + extra > MAX_EVENTS {
        return None;
    }
    Some((store, rev))
}
