use crate::{MATURITY, R, SPEC, rank};

const INDEXED: &[u8] = include_bytes!("indexed.json");
pub const MAX: usize = 1 << 26;
pub const LIMIT: usize = 2048;

#[derive(Clone)]
pub struct Calls<'a> {
    pub names: Vec<&'a str>,
    pub indexed: bool,
}

#[derive(Clone)]
pub struct Program<'a> {
    pub rank: Option<[u16; 2]>,
    pub extended: bool,
    pub mode: u8,
    pub needs: String,
    pub deals: String,
    pub op: u8,
    pub cap: u64,
    pub selector: u64,
    pub gap: u64,
    pub until: u64,
    pub calls: Calls<'a>,
}

struct View<'a>(&'a [u8]);

impl<'a> View<'a> {
    fn bytes(&mut self, n: usize) -> R<&'a [u8]> {
        let (part, rest) = self.0.split_at_checked(n).ok_or((27, 0))?;
        self.0 = rest;
        Ok(part)
    }
    fn word<const N: usize>(&mut self) -> R<[u8; N]> {
        self.bytes(N)?.try_into().map_err(|_| (27, 0))
    }
    fn name(&mut self) -> R<&'a str> {
        let n = u16::from_le_bytes(self.word()?) as usize;
        let key = std::str::from_utf8(self.bytes(n)?).map_err(|_| (27, 0))?;
        if key.is_empty() || lines::events::name(key, 500).is_err() {
            return Err((27, 0));
        }
        Ok(key)
    }
}

pub fn decode(input: &[u8]) -> R<Program<'_>> {
    let mut v = View(input);
    let contract = match v.word()? {
        [147, 3, 9, 198] => SPEC,
        [147, 3, 10, 198] => MATURITY,
        [147, 3, 11, 198] => rank::SPEC,
        [147, 3, 12, 198] => INDEXED,
        _ => return Err((27, 0)),
    };
    if u32::from_be_bytes(v.word()?) as usize != v.0.len() {
        return Err((27, 0));
    }
    if lines::to_hex(v.bytes(32)?) != deals::hash(contract) {
        return Err((31, 0));
    }
    let [mode] = v.word()?;
    let needs = lines::to_hex(v.bytes(32)?);
    let deals = lines::to_hex(v.bytes(32)?);
    let [op] = v.word()?;
    let cap = u16::from_le_bytes(v.word()?) as u64;
    let [kind] = v.word()?;
    let gap = u64::from_le_bytes(v.word()?);
    let until = u64::from_le_bytes(v.word()?);
    let [count] = v.word()?;
    if mode > 2 || op > 1 || kind > 3 {
        return Err((26, 0));
    }
    if !(1..=4096).contains(&cap) || count > 2 {
        return Err((4, 0));
    }
    let mut calls = Vec::with_capacity(count.into());
    for _ in 0..count {
        calls.push(v.name()?)
    }
    let indexed = contract == INDEXED;
    let selected = if indexed {
        let spec: serde_json::Value = serde_json::from_slice(INDEXED).map_err(|_| (27, 0))?;
        if spec["base"][1] != deals::hash(MATURITY)
            || spec["rank"][1] != deals::hash(rank::SPEC)
            || spec["limits"]["orders"] != crate::stream::ORDER_LIMIT
            || spec["limits"]["ledger"] != MAX
            || spec["limits"]["page"] != crate::PAGE
        {
            return Err((31, 0));
        }
        match v.word()? {
            [0] => false,
            [1] => true,
            _ => return Err((26, 0)),
        }
    } else {
        contract == rank::SPEC
    };
    let rank = if selected {
        let a = u16::from_le_bytes(v.word()?);
        let b = u16::from_le_bytes(v.word()?);
        if b == 0 || a > b {
            return Err((26, 0));
        }
        Some([a, b])
    } else {
        None
    };
    if !v.0.is_empty() {
        return Err((27, 0));
    }
    Ok(Program {
        rank,
        extended: contract != SPEC,
        mode,
        needs,
        deals,
        op,
        cap,
        selector: kind.into(),
        gap,
        until,
        calls: Calls {
            names: calls,
            indexed,
        },
    })
}
