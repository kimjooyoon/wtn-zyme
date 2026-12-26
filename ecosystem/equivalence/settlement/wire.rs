use super::{Fault, R, SPEC};
use serde_json::{Value, json};
use std::borrow::Cow;
use std::collections::BTreeSet;

pub const MAX: usize = 1 << 24;
pub const OUTPUT: usize = 1 << 26;
pub const N: usize = 65536;

pub enum Call<'a> {
    Export(Vec<&'a str>),
    Check(Cow<'a, str>),
    Prior(usize),
    Absent,
}

pub struct Batch<'a> {
    pub needs: String,
    pub deals: String,
    pub ops: Vec<(u64, Call<'a>)>,
    pub refs: Vec<usize>,
    pub limits: BTreeSet<u64>,
    pub order: bool,
}

struct Data<'a>(&'a [u8]);

impl<'a> Data<'a> {
    fn take(&mut self, n: usize) -> R<&'a [u8]> {
        let (b, rest) = self.0.split_at_checked(n).ok_or((27, 0))?;
        self.0 = rest;
        Ok(b)
    }

    fn word<const K: usize>(&mut self) -> R<[u8; K]> {
        self.take(K)?.try_into().map_err(|_| (27, 0))
    }

    fn size(&mut self) -> R<usize> {
        Ok(u32::from_le_bytes(self.word()?) as usize)
    }

    fn text(&mut self, len: usize) -> R<&'a str> {
        std::str::from_utf8(self.take(len)?).map_err(|_| (27, 0))
    }
}

pub struct Header<'a> {
    pub hash: &'a str,
    pub bytes: u64,
    pub finished: u64,
}

pub fn records(data: &str) -> impl Iterator<Item = &str> {
    data.lines().map(str::trim).filter(|x| !x.is_empty())
}

pub fn header(line: &str) -> Result<Header<'_>, Value> {
    let mut words = line.split([' ', '=']);
    let fail = || json!({"error":"unverifiable","missing":"ledger="});
    let numeric = |x: &str| {
        x.parse::<u64>()
            .map_err(|_| json!({"error":"unverifiable","word":x}))
    };
    let (Some("ledger"), Some(hash), Some("bytes"), Some(length)) =
        (words.next(), words.next(), words.next(), words.next())
    else {
        return Err(fail());
    };
    let count = match (words.next(), words.next(), words.next()) {
        (None, None, None) => "0",
        (Some("finished"), Some(n), None) => n,
        _ => return Err(fail()),
    };
    Ok(Header {
        hash,
        bytes: numeric(length)?,
        finished: numeric(count)?,
    })
}

pub fn decode(body: &[u8]) -> R<Batch<'_>> {
    let mut b = Data(body);
    if b.take(4)? != [147, 3, 6, 198] || u32::from_be_bytes(b.word()?) as usize != b.0.len() {
        return Err((27, 0));
    }
    if lines::to_hex(b.take(32)?) != deals::hash(SPEC) {
        return Err((31, 0));
    }
    let needs = lines::to_hex(b.take(32)?);
    let deals = lines::to_hex(b.take(32)?);
    let n = b.size()?;
    if !(1..=N).contains(&n) {
        return Err((4, 0));
    }
    let mut ops = Vec::with_capacity(n);
    let mut refs = vec![0; n];
    let mut limits = BTreeSet::new();
    let mut order = false;
    let mut names = 0usize;
    for i in 0..n {
        let [tag] = b.word()?;
        let mut parse = || -> Result<_, Fault> {
            match tag & 127 {
                0 => {
                    let count = u16::from_le_bytes(b.word()?) as usize;
                    names += count;
                    if count > 32768 || names > 1 << 20 {
                        return Err((4, i));
                    }
                    let mut ids = Vec::with_capacity(count);
                    for _ in 0..count {
                        let len = u16::from_le_bytes(b.word()?) as usize;
                        let id = b.text(len)?;
                        if id.is_empty() || lines::events::name(id, 500).is_err() {
                            return Err((27, i));
                        }
                        ids.push(id)
                    }
                    order |= ids.is_empty();
                    Ok(Call::Export(ids))
                }
                1 => {
                    let len = b.size()?;
                    let raw = b.text(len)?;
                    if raw.trim().is_empty() {
                        return Ok(Call::Absent);
                    }
                    let data = if raw.trim_start().starts_with('"') {
                        serde_json::from_str::<String>(raw)
                            .map(Cow::Owned)
                            .unwrap_or(Cow::Borrowed(raw))
                    } else {
                        Cow::Borrowed(raw)
                    };
                    if let Ok(h) = header(records(&data).next().unwrap_or_default()) {
                        limits.insert(h.bytes);
                        order |= h.finished != 0;
                    }
                    Ok(Call::Check(data))
                }
                2 => {
                    let j = b.size()?;
                    if !matches!(ops.get(j), Some((_, Call::Export(_)))) {
                        return Err((23, i));
                    }
                    refs[j] = i;
                    Ok(Call::Prior(j))
                }
                _ => Err((26, i)),
            }
        };
        let op = parse().map_err(|(e, _)| (e, i))?;
        ops.push((u64::from(tag >> 7), op));
    }
    if !b.0.is_empty() {
        return Err((27, n));
    }
    Ok(Batch {
        needs,
        deals,
        ops,
        refs,
        limits,
        order,
    })
}
