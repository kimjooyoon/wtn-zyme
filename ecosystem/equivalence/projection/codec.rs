use crate::{R, SPEC};

pub const LIMIT: usize = 1 << 24;
pub const MAX: usize = 1 << 26;
pub const NAMES: [&str; 10] = [
    "audit",
    "balance",
    "claim",
    "usage",
    "offers",
    "read",
    "phase_totals",
    "phase_counts",
    "phases",
    "phase_runs",
];
pub struct Ask<'a> {
    pub op: u8,
    pub args: Vec<&'a str>,
}

pub struct Program<'a> {
    pub mode: u8,
    pub needs: String,
    pub deals: String,
    pub calls: Vec<Ask<'a>>,
}

struct Data<'a>(&'a [u8]);
impl<'a> Data<'a> {
    fn bytes(&mut self, n: usize) -> R<&'a [u8]> {
        let (data, rest) = self.0.split_at_checked(n).ok_or((27, 0))?;
        self.0 = rest;
        Ok(data)
    }
    fn word<const K: usize>(&mut self) -> R<[u8; K]> {
        self.bytes(K)?.try_into().map_err(|_| (27, 0))
    }
    fn size(&mut self) -> R<usize> {
        Ok(u16::from_le_bytes(self.word()?) as usize)
    }
    fn name(&mut self) -> R<&'a str> {
        let n = self.size()?;
        let word = std::str::from_utf8(self.bytes(n)?).map_err(|_| (27, 0))?;
        if n == 0 || lines::events::name(word, 500).is_err() {
            return Err((27, 0));
        }
        Ok(word)
    }
}

pub fn unpack(data: &[u8]) -> R<Program<'_>> {
    let mut reader = Data(data);
    if reader.bytes(4)? != [147, 3, 8, 198]
        || u32::from_be_bytes(reader.word()?) as usize != reader.0.len()
    {
        return Err((27, 0));
    }
    if lines::to_hex(reader.bytes(32)?) != deals::hash(SPEC) {
        return Err((31, 0));
    }
    let [mode] = reader.word()?;
    if mode > 2 {
        return Err((26, 0));
    }
    let needs = lines::to_hex(reader.bytes(32)?);
    let deals = lines::to_hex(reader.bytes(32)?);
    let n = reader.size()?;
    if !(1..=4096).contains(&n) {
        return Err((4, 0));
    }
    let mut calls = Vec::with_capacity(n);
    let mut total = 0;
    for i in 0..n {
        let [op] = reader.word()?;
        let m = reader.size()?;
        let limit = match op {
            0 | 2 | 3 | 5 | 6 => 1,
            1 | 4 => 2,
            7..=9 => 32769,
            _ => return Err((26, i)),
        };
        total += m;
        if m > limit || total > 262144 {
            return Err((4, i));
        }
        let mut args = Vec::with_capacity(m);
        for _ in 0..m {
            args.push(reader.name().map_err(|(e, _)| (e, i))?)
        }
        calls.push(Ask { op, args });
    }
    if !reader.0.is_empty() {
        return Err((27, n));
    }
    Ok(Program {
        mode,
        needs,
        deals,
        calls,
    })
}
