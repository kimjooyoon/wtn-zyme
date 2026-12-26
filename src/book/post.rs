use super::{Event, MAX_EVENTS, R, Value, held, json};
use sha2::{Digest, Sha256};
use std::fmt::Write;

pub fn valid([op, who, arg, n]: Event) -> bool {
    who <= 65535
        && arg <= 65535
        && match op {
            2..=4 => arg == 0 && (1..=1_000_000_000).contains(&n),
            5 => (2..=1_000_000_000).contains(&n),
            6 => n == 0,
            7 => who != arg && (2..=1_000_000_000).contains(&n),
            _ => false,
        }
}

pub fn statement(text: &mut String, e @ [op, who, arg, n]: Event) -> Option<()> {
    if !valid(e) {
        return None;
    }
    match op {
        2 => write!(text, "deposit a{who} {n}"),
        3 => write!(text, "grant a{who} {n}"),
        4 => write!(text, "withdraw a{who} {n}"),
        5 => write!(text, "offer c{arg} a{who} {n}"),
        6 => write!(text, "cancel c{arg} a{who}"),
        7 => write!(text, "pay a{who} a{arg} {n}"),
        _ => return None,
    }
    .ok()
}

pub struct Binding(Sha256);

impl Binding {
    pub fn new(mode: u8, rev: &[u8; 32], bytes: &[u8]) -> Self {
        Self(
            Sha256::new()
                .chain_update([64, 1, mode])
                .chain_update(rev)
                .chain_update(bytes),
        )
    }
    pub fn extend(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }
    pub fn finish(self) -> [u8; 32] {
        self.0.finalize().into()
    }
}

pub fn seal(mode: u8, rev: &[u8; 32], body: &[u8]) -> [u8; 32] {
    Binding::new(mode, rev, body).finish()
}

pub(crate) fn lower(
    mode: &Value,
    rev: &Value,
    events: &Value,
    queries: &Value,
    plan: Option<&crate::Plan>,
) -> R<Value> {
    let Some(m @ (74 | 76)) = mode.as_u64() else {
        return Err((27, 1));
    };
    let mut pin = [0; 32];
    let hex = rev
        .as_str()
        .filter(|s| {
            s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
        })
        .ok_or((27, 2))?;
    hex::decode_to_slice(hex, &mut pin).map_err(|_| (27, 2))?;
    let rows = events.as_array().ok_or((27, 3))?;
    let asks = queries.as_array().ok_or((27, 4))?;
    if !(1..=MAX_EVENTS).contains(&rows.len()) || !(1..=MAX_EVENTS).contains(&asks.len()) {
        return Err((4, 0));
    }
    let mut text = String::with_capacity(16 * rows.len() + 14 * asks.len());
    let mut debit = 0;
    held::for_writes(rows, plan, |i, e| {
        statement(&mut text, e).ok_or((27, i))?;
        text.push('\n');
        debit += e[3];
        Ok(())
    })?;
    let cut = text.len();
    for (i, row) in asks.iter().enumerate() {
        let (id, from) = held::query(row, i)?;
        match from {
            None => writeln!(&mut text, "balance a{id}"),
            Some(c) => writeln!(&mut text, "balance a{id} c{c}"),
        }
        .map_err(|_| (11, i))?;
    }
    let key = hex::encode(seal(m as u8, &pin, text.as_bytes()));
    Ok(json!([
        64,
        [mode, 3, rev, key],
        [rows.len(), debit, asks.len(), cut, text.len()],
        text
    ]))
}
