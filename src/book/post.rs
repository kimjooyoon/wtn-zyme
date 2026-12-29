use super::{Event, MAX_EVENTS, R, Value, held, json, phase, phase::batch::compact};
use sha2::{Digest, Sha256};
use std::fmt::Write;
pub mod input;
pub fn valid_claim([op, actor, claim, n]: Event) -> bool {
    op == 8
        && actor <= 65535
        && claim <= 65535
        && (8..=4_000_000_000).contains(&n)
        && n.is_multiple_of(4)
}

pub fn claim_statement(text: &mut String, event @ [_, actor, claim, _]: Event) -> Option<()> {
    if !valid_claim(event) {
        return None;
    }
    write!(text, "claim c{claim} a{actor}").ok()
}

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
        replay(self.count, self.actors, self.cursors.into_iter())
    }

    pub fn queries(&self) -> impl ExactSizeIterator<Item = (u16, Option<u16>)> + Clone {
        replay(self.count, &self.actors, self.cursors.iter().copied())
    }
}

fn replay(
    n: usize,
    actors: impl AsRef<[u16]> + Clone,
    cursors: impl Iterator<Item = (u16, u16)> + Clone,
) -> impl ExactSizeIterator<Item = (u16, Option<u16>)> + Clone {
    let mut cursors = cursors.peekable();
    (0..n).map(move |i| {
        let from = cursors.next_if(|p| usize::from(p.0) == i).map(|p| p.1);
        let actors = actors.as_ref();
        (actors[i % actors.len()], from)
    })
}

fn extend(rows: &[Value], links: &[u16], mut len: usize, row: &Value) -> usize {
    loop {
        if &rows[len] == row {
            return len + 1;
        }
        if len == 0 {
            return 0;
        }
        len = usize::from(links[len - 1]);
    }
}

fn overlap(rows: &[Value], links: &mut Vec<u16>, len: usize, row: &Value) -> usize {
    if &rows[len] == row {
        return len + 1;
    }
    if len == 0 {
        return 0;
    }
    const _: () = assert!(MAX_EVENTS <= u16::MAX as usize + 1);
    while links.len() < len {
        let prefix = links.last().map_or(0, |&n| {
            extend(rows, links, usize::from(n), &rows[links.len()])
        });
        links.push(prefix as u16);
    }
    extend(rows, links, usize::from(links[len - 1]), row)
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
    let digits = |n: u16| n.max(1).ilog10() as usize + 1;
    let size =
        |(who, cursor): (u16, Option<u16>)| 3 + digits(who) + cursor.map_or(0, |c| 1 + digits(c));
    let mut pattern = Vec::new();
    let mut next = 0;
    let mut plain = 1;
    let mut prefix = 1;
    let mut period = 0;
    for (i, row) in asks.iter().enumerate() {
        let q = held::query(row, i)?;
        plain += size(q);
        if pattern.get(next) == Some(&q) {
            next += 1;
            if next == period {
                next = 0;
            }
            continue;
        }
        if period > 1 && period < i {
            let mut links = Vec::new();
            let mut border = overlap(asks, &mut links, i - period, row);
            for (j, later) in asks.iter().enumerate().skip(i + 1) {
                plain += size(held::query(later, j)?);
                border = overlap(asks, &mut links, border, later);
            }
            let exact = total - border;
            if exact < period || asks[exact..] != asks[..border] {
                return Err((31, 2));
            }
            for (j, part) in asks.iter().enumerate().take(exact).skip(period) {
                prefix += size(held::query(part, j)?);
            }
            period = exact;
            break;
        }
        super::index::seal(&mut pattern, i, q);
        next = 0;
        prefix = plain;
        period = i + 1;
    }
    let compact = prefix + 6 + total.ilog10() as usize;
    let (choice, cost) = if kind == 2 || compact < plain {
        (json!([kind, total, &asks[..period]]), compact)
    } else {
        (queries.clone(), plain)
    };
    Ok(Value::Array(vec![
        json!(64),
        json!([total, period, plain, cost]),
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

pub(super) fn question(text: &mut String, (id, from): (u16, Option<u16>)) -> std::fmt::Result {
    match from {
        None => writeln!(text, "balance a{id}"),
        Some(c) => writeln!(text, "balance a{id} c{c}"),
    }
}

pub(super) fn lower_hex(s: &str) -> bool {
    s.bytes().all(|b| matches!(b, b'0'..=b'9'|b'a'..=b'f'))
}
pub(super) fn revision(rev: &Value) -> R<[u8; 32]> {
    let mut pin = [0; 32];
    let hex = rev
        .as_str()
        .filter(|s| s.len() == 64 && lower_hex(s))
        .ok_or((27, 2))?;
    hex::decode_to_slice(hex, &mut pin).map_err(|_| (27, 2))?;
    Ok(pin)
}
pub(crate) fn dispatch(args: &[Value], bank: &crate::library::Bank) -> R<Value> {
    match args {
        [mode, ..] if mode == phase::matrix::OP => phase::matrix::compile(args),
        [mode, rev, rows, cap] if mode == 127 => phase::batch::compile(rev, rows, cap),
        [mode, rev, rows, cap] if mode == 130 => phase::batch::runs::compile(rev, rows, cap),
        [mode, rev, rows, cap] if mode == 132 => phase::batch::runs::lower(rev, rows, cap),
        [mode, rev, window, cap] if mode == 126 => phase::sweep::compile(rev, window, cap),
        [op, src, by, cap] if op == compact::patch::OP => compact::patch::compile(src, by, cap),
        [mode, src, cap] if mode == compact::OP => compact::compile(src, cap),
        [mode, parts, cap] if mode == phase::pack::OP => phase::pack::plan(parts, cap),
        [mode, tag, raw, cap] if mode == 124 => phase::residual(tag, raw, cap),
        [mode, tag, raw] if mode == 125 => phase::reduction(tag, raw),
        [mode, ..] if matches!(mode.as_u64(), Some(120..=122)) => {
            super::fused::history::compile(args)
        }
        [mode, ..] if matches!(mode.as_u64(), Some(117 | 129 | 137)) => {
            super::fused::recovery::compile(args, bank)
        }
        [mode, rev, mask, spans] if mode == 115 => phase::inspect(rev, mask, spans),
        [mode, rev, mask, spans, cap] if mode == 112 => phase::compile(rev, mask, spans, cap),
        [mode, rest @ ..] if mode == 108 => crate::grants::retained(rest).ok_or((27, 1)),
        [mode, ..] if matches!(mode.as_u64(), Some(106 | 107 | 109..=111 | 116 | 118 | 119)) => {
            crate::Agent::column_request(args)
        }
        [mode, roots, steps, cap] if mode == 105 => crate::Epochs::open(roots)?.run(steps, cap),
        [kind, rows] if kind == 3 => super::series::plan(rows),
        [kind, queries] if kind == 77 => super::cycle::infer(queries),
        [kind, count, pattern] if kind == 77 => super::cycle::compile(count, pattern),
        [kind, count, pattern] if kind == 98 => super::cycle::route(count, pattern),
        [mode, rev, queries, limit] if mode == 103 => super::scatter::compile(rev, queries, limit),
        [mode, .., limit] if matches!(mode.as_u64(), Some(104 | 113 | 114 | 128 | 131 | 136)) => {
            let limit = limit.as_u64().ok_or((27, 5))?;
            Ok(super::fused::prepare(&args[..args.len() - 1], bank)?.view(limit))
        }
        [kind, queries] => plan_reads(kind, queries),
        [mode, rev, who, pairs] if mode == 82 => super::draft::plan(rev, who, pairs),
        [mode, draft, tag, grant] if mode == 83 => super::draft::review(draft, tag, grant),
        [mode, rev, policy, cash, offers] if mode == 90 => {
            super::market::plan(rev, policy, cash, offers)
        }
        [mode, draft, tag, grant] if mode == 95 => super::market::seal_approval(draft, tag, grant),
        [mode, draft, tag, grant] if mode == 91 => super::market::prepare(draft, tag, grant),
        [mode, rev, who, pairs] if mode == 84 => super::selection::plan(rev, who, pairs),
        [mode, draft, tag, grant] if mode == 85 => super::selection::prepare(draft, tag, grant),
        [mode, rev, writes, reads, rest @ ..]
            if (mode == 79 || mode == 81 || mode == 102) && rest.len() <= 1 =>
        {
            preview(
                mode,
                rev,
                writes,
                reads,
                rest.first().unwrap_or(&Value::Null),
            )
        }
        [mode, rev, rows, queries] => lower(mode, rev, rows, queries, None),
        [mode, rev, job, inputs, queries] if mode == 74 || mode == 76 || mode == 78 => {
            let product = bank.product(job)?;
            lower(mode, rev, inputs, queries, Some(&product.plan))
        }
        _ => Err((27, 1)),
    }
}

pub(crate) fn preview(
    mode: &Value,
    rev: &Value,
    events: &Value,
    queries: &Value,
    grant: &Value,
) -> R<Value> {
    super::program::lower(
        match mode.as_u64() {
            Some(81) => 80,
            Some(102) => 101,
            _ => 78,
        },
        rev,
        &revision(rev)?,
        events,
        queries,
        Some(grant),
    )
}

pub(crate) fn lower(
    mode: &Value,
    rev: &Value,
    events: &Value,
    queries: &Value,
    plan: Option<&crate::Plan>,
) -> R<Value> {
    let Some(m @ (74 | 76 | 78 | 80 | 101)) = mode.as_u64() else {
        return Err((27, 1));
    };
    let pin = revision(rev)?;
    if matches!(m, 78 | 80 | 101) {
        if plan.is_some() {
            return Err((27, 1));
        }
        return super::program::lower(m as u8, rev, &pin, events, queries, None);
    }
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
    let full = 16 * rows.len() + 14 * asks.len();
    let mut text = String::with_capacity(if header { 4096 } else { full });
    let mut hash = header.then(|| Binding::new(m as u8, &pin, &[]));
    let mut debit = 0;
    let mut writes = 0;
    let mut flushed = 0;
    held::for_writes(rows, plan, |i, e| {
        statement(&mut text, e).ok_or((27, i))?;
        text.push('\n');
        if text.len() >= 4032
            && let Some(h) = hash.as_mut()
        {
            h.extend(text.as_bytes());
            flushed += text.len();
            text.clear();
        }
        debit += e[3];
        writes += 1;
        Ok(())
    })?;
    let cut = text.len();
    let mut tail = 0;
    let rest = total % asks.len();
    for (i, row) in asks.iter().enumerate() {
        question(&mut text, held::query(row, i)?).map_err(|_| (11, i))?;
        if i + 1 == rest {
            tail = text.len() - cut;
        }
    }
    let width = text.len() - cut;
    let copies = total / asks.len();
    let bytes = flushed + cut + copies * width + tail;
    let (digest, body) = if let Some(mut h) = hash {
        h.extend(text.as_bytes());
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
        json!([writes, debit, total, flushed + cut, bytes]),
        body,
    ]))
}
