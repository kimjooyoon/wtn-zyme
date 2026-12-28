use super::*;
use lines::{Signer, Text};
use wtn_zyme::book::{Book, MAX_EVENTS, phase::PhaseBook};

pub(super) type Projection = View<Book<64, true>>;

pub(super) struct View<M> {
    text: Text,
    pub(super) book: M,
}

pub(super) use wtn_zyme::book::post::input::{decode, id};

fn invalid() -> String {
    "27".to_string()
}

trait Model: Default + Sync {
    fn permits(&self, event: Event) -> bool;
    fn append(&mut self, event: Event) -> R<Receipt>;
}

impl Model for Book<64, true> {
    fn permits(&self, e: Event) -> bool {
        self.accepts(e)
    }
    fn append(&mut self, e: Event) -> R<Receipt> {
        self.apply(e)
    }
}

impl Model for PhaseBook {
    fn permits(&self, e: Event) -> bool {
        self.accepts(e)
    }
    fn append(&mut self, e: Event) -> R<Receipt> {
        self.apply(e)
    }
}

impl<M: Model> Document for View<M> {
    const VALIDATES_ON_ADD: bool = true;
    const LONGEST_LINE: usize = Ledger::LONGEST_LINE;
    fn new(text: Text) -> Self {
        Self {
            text,
            book: M::default(),
        }
    }
    fn text(&mut self) -> &mut Text {
        &mut self.text
    }
    fn check(&self, line: &str) -> Result<(), String> {
        decode(line)
            .filter(|e| self.book.permits(*e))
            .map(|_| ())
            .ok_or_else(invalid)
    }
    fn add(&mut self, _: u64, line: &str) -> Result<(), String> {
        let e = decode(line).ok_or_else(invalid)?;
        let r = self.book.append(e).map_err(|_| invalid())?;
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
    open(path)
}
pub(super) fn phases(path: &Path) -> Store<View<PhaseBook>> {
    open(path)
}
fn open<M: Model>(path: &Path) -> Store<View<M>> {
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
