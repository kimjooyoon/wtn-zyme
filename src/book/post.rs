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

#[derive(Default)]
pub struct Reads {
    actors: Vec<u16>,
    cursors: Vec<(u16, u16)>,
    count: usize,
}

impl Reads {
    pub fn push(&mut self, actor: u16, from: Option<u16>) -> R<()> {
        if self.count == MAX_EVENTS {
            return Err((4, self.count));
        }
        super::index::seal(&mut self.actors, self.count, actor);
        if let Some(cursor) = from {
            self.cursors.push((self.count as u16, cursor));
        }
        self.count += 1;
        Ok(())
    }

    pub fn layout(&self) -> [usize; 3] {
        [self.count, self.actors.len(), self.cursors.len()]
    }

    pub fn replay(self) -> impl ExactSizeIterator<Item = (u16, Option<u16>)> {
        let mut cursors = self.cursors.into_iter().peekable();
        (0..self.count).map(move |i| {
            let from = cursors.next_if(|p| usize::from(p.0) == i).map(|p| p.1);
            (self.actors[i % self.actors.len()], from)
        })
    }
}

pub(crate) fn plan_reads(kind: &Value, queries: &Value) -> R<Value> {
    if kind != 1 && kind != 2 {
        return Err((27, 1));
    }
    let asks = queries.as_array().ok_or((27, 2))?;
    let total = asks.len();
    if !(1..=MAX_EVENTS).contains(&total) {
        return Err((4, 2));
    }
    let mut pattern = Vec::new();
    let digits = |n: u16| n.max(1).ilog10() as usize + 1;
    let mut plain = 1;
    let mut period = 0;
    for (i, row) in asks.iter().enumerate() {
        let q = held::query(row, i)?;
        plain += 3 + digits(q.0) + q.1.map_or(0, |c| 1 + digits(c));
        super::index::seal(&mut pattern, i, q);
        if pattern.len() == i + 1 {
            period = plain;
        }
    }
    let compact = period + 6 + total.ilog10() as usize;
    let (choice, cost) = if kind == 2 || compact < plain {
        (json!([kind, total, &asks[..pattern.len()]]), compact)
    } else {
        (queries.clone(), plain)
    };
    Ok(Value::Array(vec![
        json!(64),
        json!([total, pattern.len(), plain, cost]),
        choice,
    ]))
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
    let raw = queries.as_array().ok_or((27, 4))?;
    let (asks, total, header) = match raw.as_slice() {
        [kind, n, pattern] if kind == 1 || kind == 2 => {
            let n = n
                .as_u64()
                .filter(|n| *n <= MAX_EVENTS as u64)
                .ok_or((4, 4))?;
            (pattern.as_array().ok_or((27, 4))?, n as usize, kind == 2)
        }
        _ => (raw, raw.len(), false),
    };
    if !(1..=MAX_EVENTS).contains(&rows.len())
        || !(1..=MAX_EVENTS).contains(&total)
        || !(1..=total).contains(&asks.len())
    {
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
    let mut tail = 0;
    let rest = total % asks.len();
    for (i, row) in asks.iter().enumerate() {
        let (id, from) = held::query(row, i)?;
        match from {
            None => writeln!(&mut text, "balance a{id}"),
            Some(c) => writeln!(&mut text, "balance a{id} c{c}"),
        }
        .map_err(|_| (11, i))?;
        if i + 1 == rest {
            tail = text.len() - cut;
        }
    }
    let width = text.len() - cut;
    let copies = total / asks.len();
    let bytes = cut + copies * width + tail;
    let (digest, body) = if header {
        let mut h = Binding::new(m as u8, &pin, text.as_bytes());
        for _ in 1..copies {
            h.extend(&text.as_bytes()[cut..]);
        }
        h.extend(&text.as_bytes()[cut..cut + tail]);
        (h.finish(), Value::Null)
    } else {
        text.reserve_exact(bytes - text.len());
        for _ in 1..copies {
            text.extend_from_within(cut..cut + width);
        }
        text.extend_from_within(cut..cut + tail);
        (seal(m as u8, &pin, text.as_bytes()), Value::String(text))
    };
    Ok(Value::Array(vec![
        json!(64),
        json!([mode, 3, rev, hex::encode(digest)]),
        json!([rows.len(), debit, total, cut, bytes]),
        body,
    ]))
}
