use super::*;
use lines::{Signer, Text};
use wtn_zyme::book::{Book, MAX_EVENTS};

pub(super) struct Projection {
    text: Text,
    pub(super) book: Book<64, true>,
}

fn decimal(word: &str) -> Option<u64> {
    if word.is_empty() || word.len() > 10 || (word.starts_with('0') && word.len() > 1) {
        return None;
    }
    let mut num = 0;
    for x in word.bytes() {
        let digit = x.wrapping_sub(b'0');
        if digit > 9 {
            return None;
        }
        num = num * 10 + digit as u64;
    }
    Some(num)
}
pub(super) fn id(word: &str, head: char) -> Option<u64> {
    decimal(word.strip_prefix(head)?).filter(|n| *n <= 65535)
}

pub(super) fn decode(line: &str) -> Option<Event> {
    if line.len() > 48 {
        return None;
    }
    let mut fields = line.split(' ');
    let kind = fields.next()?;
    let actor = |s: &str| id(s, 'a');
    let claim = |s: &str| id(s, 'c');
    let x = fields.next()?;
    let y = fields.next()?;
    let e = match kind {
        "deposit" => [2, actor(x)?, 0, decimal(y)?],
        "grant" => [3, actor(x)?, 0, decimal(y)?],
        "withdraw" => [4, actor(x)?, 0, decimal(y)?],
        "offer" => [5, actor(y)?, claim(x)?, decimal(fields.next()?)?],
        "cancel" => [6, actor(y)?, claim(x)?, 0],
        "pay" => [7, actor(x)?, actor(y)?, decimal(fields.next()?)?],
        _ => return None,
    };
    (fields.next().is_none() && valid(e, false)).then_some(e)
}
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
