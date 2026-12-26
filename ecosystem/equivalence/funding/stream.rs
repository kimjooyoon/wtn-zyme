use crate::{PAGE, R};
use deals::{Fund, Purse};
use lines::Name;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs::File, os::unix::fs::FileExt};
use wtn_zyme::Kernel;

const _: () = assert!(PAGE > 0 && PAGE <= u64::BITS as usize);

#[path = "maturity.rs"]
mod maturity;

#[path = "indexed.rs"]
mod indexed;
pub const ORDER_LIMIT: usize = indexed::LIMIT;

#[derive(Default)]
struct Block {
    mixed: u64,
    cancelled: u64,
    paid: u64,
    reduced: u64,
    offset: u64,
    length: usize,
    last: Name,
    digest: [u8; 32],
}

struct Offer {
    id: Name,
    payer: Name,
    amount: u64,
    by: Name,
}

pub struct Group {
    ordinal: u16,
    pub fund: Fund,
    pub counted: u64,
    mixed_counted: u64,
    pub orders: u64,
    blocks: Vec<Block>,
    phase: &'static str,
}

#[derive(Default)]
pub struct State {
    accounts: BTreeMap<Name, (Purse, u16)>,
    index: Option<Box<indexed::Index>>,
    pub groups: BTreeMap<Name, Group>,
    pub active: BTreeMap<Name, Name>,
    current: Name,
    last: Name,
    pending: Option<Offer>,
    proof: Name,
    pair: Vec<u8>,
    pub day: u64,
    suffix: u64,
    mixed: u64,
    end: u64,
    offset: u64,
    hash: Sha256,
}

fn number(s: &str) -> Option<u64> {
    let mut value = 0u64;
    for digit in s.bytes() {
        if !digit.is_ascii_digit() {
            return None;
        }
        value = 10 * value + u64::from(digit - b'0');
        if value > 1_000_000_000 {
            return None;
        }
    }
    (value > 0).then_some(value)
}

fn parse<const N: usize>(text: &str) -> Option<[&str; N]> {
    let mut iter = text.split(' ');
    let mut words = [""; N];
    for word in &mut words {
        *word = iter.next()?;
        if word.is_empty() {
            return None;
        }
    }
    iter.next().is_none().then_some(words)
}

fn known(s: &str, max: usize) -> Option<&str> {
    if s.is_empty() {
        return None;
    }
    lines::events::name(s, max).ok()
}

impl State {
    pub fn start(calls: &crate::codec::Calls<'_>) -> Self {
        Self {
            index: calls.indexed.then(Box::default),
            ..Self::default()
        }
    }
    pub fn entries<'a>(
        &'a self,
        file: &'a File,
        key: &str,
        from: &'a str,
    ) -> R<Box<dyn Iterator<Item = R<Entry>> + 'a>> {
        let group = self.groups.get(key).ok_or((31, 0))?;
        Ok(match &self.index {
            Some(index) => Box::new(index.entries(group, from)),
            None => Box::new(group.entries(file, from)),
        })
    }
    fn seal(&mut self) -> Option<()> {
        if self.end == self.offset {
            return Some(());
        }
        if let Some(index) = &mut self.index {
            index.seal(&mut self.groups)?;
            self.offset = self.end;
            return Some(());
        }
        let length = usize::try_from(self.end - self.offset).ok()?;
        if length > 131072 {
            return None;
        }
        self.groups.get_mut(&self.current)?.blocks.push(Block {
            mixed: std::mem::take(&mut self.mixed),
            cancelled: 0,
            paid: 0,
            reduced: 0,
            offset: self.offset,
            length,
            last: self.last.clone(),
            digest: self.hash.finalize_reset().into(),
        });
        self.offset = self.end;
        Some(())
    }
    pub fn finish(mut self) -> Option<Self> {
        if self.pending.is_some() || self.suffix != 0 {
            return None;
        }
        self.seal()?;
        self.accounts.clear();
        self.pair = Vec::new();
        self.proof = Name::default();
        Some(self)
    }
    fn post_line(&self, line: &str) -> bool {
        if self.suffix != 0 {
            return true;
        }
        if self.current.is_empty() || line.starts_with("offer ") {
            return false;
        }
        self.index.is_none() || !(line.starts_with("grant ") || line.starts_with("deposit "))
    }

    pub fn event(&mut self, kernel: &mut Kernel<'_>, line: &str) -> Option<()> {
        if let Some(offer) = self.pending.take() {
            let ["join", id, who, key, t, c, d, e] = parse(line)? else {
                return None;
            };
            if id != offer.id || who != offer.payer {
                return None;
            }
            let target = number(t)?;
            let closes = number(c)?;
            let due = number(d)?;
            let earned = number(e)?;
            if e.starts_with('0') || closes >= due {
                return None;
            }
            let (purse, actor) = self.accounts.get_mut(who)?;
            let actor = *actor;
            let &[1, free, left, counted] = kernel
                .apply(&[purse.free, purse.earned, offer.amount, earned])
                .ok()?
            else {
                return None;
            };
            *purse = Purse { free, earned: left };
            let changing = key != self.current;
            let exists = changing && self.groups.contains_key(key);
            if exists && self.index.is_none() {
                return None;
            }
            if changing && !exists {
                if self.groups.len() >= 8192 {
                    return None;
                }
                if self.index.is_none() {
                    self.seal()?;
                }
                self.current = known(key, 500)?.into();
                let ordinal = u16::try_from(self.groups.len()).ok()?;
                if let Some(index) = &mut self.index {
                    index.funds.push(self.current.clone());
                }
                self.active
                    .insert(format!("{closes:010} {key}").into(), self.current.clone());
                self.groups.insert(
                    self.current.clone(),
                    Group {
                        ordinal,
                        fund: Fund {
                            target,
                            closes,
                            due,
                            proof: self.proof.clone(),
                            by: offer.by.clone(),
                            right: None,
                        },
                        orders: 0,
                        counted: 0,
                        mixed_counted: 0,
                        blocks: Vec::new(),
                        phase: "funding",
                    },
                );
            }
            let group = self.groups.get_mut(key)?;
            let f = &group.fund;
            if f.target != target
                || f.closes != closes
                || f.due != due
                || f.by != offer.by
                || f.proof != self.proof
                || f.right.is_some()
            {
                return None;
            }
            if offer.amount != earned {
                if self.index.is_none() {
                    self.mixed |= 1u64 << (group.orders % PAGE as u64);
                }
                group.mixed_counted += counted;
            }
            group.counted += counted;
            group.orders += 1;
            if let Some(index) = &mut self.index {
                index.add(&offer.id, actor, group.ordinal, offer.amount, earned)?;
                self.end += line.len() as u64 + 1;
                return Some(());
            }
            self.last = offer.id;
            self.pair.extend_from_slice(line.as_bytes());
            self.pair.push(b'\n');
            self.hash.update(&self.pair);
            self.end += self.pair.len() as u64;
            if group.orders.is_multiple_of(PAGE as u64) {
                self.seal()?;
            }
        } else if self.post_line(line) {
            if line.len() > deals::LINE_BYTES
                || !matches!(
                    line.split(' ').next()?,
                    "cancel" | "reserve" | "prove" | "reuse" | "day" | "season"
                )
            {
                return None;
            }
            if self.suffix == 0 {
                self.seal()?;
            }
            self.suffix += line.len() as u64 + 1;
            self.hash.update(line.as_bytes());
            self.hash.update(b"\n");
        } else if let Some(fields) = line.strip_prefix("offer ") {
            let mut fields = fields.splitn(4, ' ');
            let id = known(fields.next()?, 500)?;
            let who = known(fields.next()?, 100)?;
            let amount = number(fields.next()?)?;
            let tail = fields.next()?;
            let (by, proof) = match tail.split_once(' ') {
                Some((by, proof)) => (known(by, 100)?, proof),
                None => ("", tail),
            };
            if (self.index.is_none() && id <= self.last.as_str()) || by == who {
                return None;
            }
            if self.proof.is_empty() || self.proof != proof {
                let sha = proof.strip_prefix("sha256-")?;
                if sha.len() != 64
                    || !sha
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                {
                    return None;
                }
                self.proof = proof.into();
            }
            if self.index.is_some() {
                self.end += line.len() as u64 + 1;
            } else {
                self.pair.clear();
                self.pair.extend_from_slice(line.as_bytes());
                self.pair.push(b'\n');
            }
            self.pending = Some(Offer {
                id: id.into(),
                payer: who.into(),
                amount,
                by: by.into(),
            });
        } else {
            let [op, who, n] = parse(line)?;
            let amount = number(n)?;
            let who = known(who, 100)?;
            let ordinal = u16::try_from(self.accounts.len()).ok()?;
            let (wallet, _) = self.accounts.entry(who.into()).or_insert_with(|| {
                if let Some(index) = &mut self.index {
                    index.actors.push(who.into());
                }
                (Purse::default(), ordinal)
            });
            match op {
                "grant" => wallet.free += amount,
                "deposit" => wallet.earned += amount,
                _ => return None,
            }
            if self.accounts.len() > 8192 {
                return None;
            }
            self.end += line.len() as u64 + 1;
            if self.index.is_none() {
                self.offset = self.end;
            }
        }
        Some(())
    }
}

pub struct Entry {
    pub id: Name,
    pub payer: Name,
    pub amount: u64,
    pub earned: u64,
    pub free: u64,
    pub phase: &'static str,
}

fn decode(bytes: &[u8]) -> R<Vec<Entry>> {
    let mut lines = std::str::from_utf8(bytes).map_err(|_| (31, 0))?.lines();
    let mut items = Vec::with_capacity(PAGE);
    while let Some(offer) = lines.next() {
        let mut iter = offer.split(' ').skip(1);
        let id = iter.next().ok_or((31, 0))?;
        let payer = iter.next().ok_or((31, 0))?;
        let amount = iter.next().and_then(number).ok_or((31, 0))?;
        let earned = lines
            .next()
            .and_then(|s| s.rsplit(' ').next())
            .and_then(number)
            .ok_or((31, 0))?;
        items.push(Entry {
            id: id.into(),
            payer: payer.into(),
            amount,
            earned,
            free: amount.checked_sub(earned).ok_or((31, 0))?,
            phase: "funding",
        });
    }
    Ok(items)
}

impl Block {
    fn load(&self, file: &File, raw: &mut Vec<u8>) -> R<Vec<Entry>> {
        raw.resize(self.length, 0);
        file.read_exact_at(raw, self.offset).map_err(|_| (31, 0))?;
        if <[u8; 32]>::from(Sha256::digest(&*raw)) != self.digest {
            return Err((31, 0));
        }
        decode(raw)
    }
    fn show(&self, entry: &mut Entry, i: usize, phase: &'static str) {
        let mask = 1u64 << i;
        if self.reduced & mask != 0 {
            entry.amount = entry.earned;
            entry.free = 0;
        }
        entry.phase = if self.paid & mask != 0 {
            "paid"
        } else if self.cancelled & mask != 0 {
            "cancelled"
        } else {
            phase
        };
        if matches!(entry.phase, "paid" | "cancelled" | "ignored") {
            entry.free = 0;
            entry.earned = 0;
        }
    }
}

impl Group {
    pub fn entries<'a>(
        &'a self,
        file: &'a File,
        from: &'a str,
    ) -> impl Iterator<Item = R<Entry>> + 'a {
        let start = self.blocks.partition_point(|b| b.last.as_str() < from);
        let mut raw = Vec::new();
        self.blocks[start..].iter().flat_map(move |block| {
            let rows = block.load(file, &mut raw).map(|mut entries| {
                for (i, entry) in entries.iter_mut().enumerate() {
                    block.show(entry, i, self.phase);
                }
                entries
            });
            let (entries, error) = match rows {
                Ok(entries) => (entries, None),
                Err(e) => (Vec::new(), Some(e)),
            };
            entries
                .into_iter()
                .filter(move |e| e.id.as_str() >= from)
                .map(Ok)
                .chain(error.map(Err))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io::Write, os::unix::fs::OpenOptionsExt};

    fn run(n: usize, check: impl FnOnce(State, &[u8])) {
        let spec: serde_json::Value = serde_json::from_slice(crate::SPEC).unwrap();
        let code: Vec<u8> = serde_json::from_value(spec["code"][0].clone()).unwrap();
        let program = wtn_zyme::compile(&code).unwrap();
        let mut kernel = program.kernel().unwrap();
        let mut state = State::default();
        let mut raw = Vec::new();
        for line in ["deposit p 1000000", "grant p 2"] {
            state.event(&mut kernel, line).unwrap();
            writeln!(&mut raw, "{line}").unwrap();
        }
        let hash = deals::hash(b"x");
        for i in 0..n {
            let earned = if i == 0 { 19 } else { 21 };
            for value in [
                format!("offer a.{i:05} p 21 sha256-{hash}"),
                format!("join a.{i:05} p f 10 8 9 {earned}"),
            ] {
                state.event(&mut kernel, &value).unwrap();
                writeln!(&mut raw, "{value}").unwrap();
            }
        }
        check(state.finish().unwrap(), &raw)
    }

    #[test]
    fn decimal_amounts() {
        for (word, expected) in [
            ("", None),
            ("0", None),
            ("000", None),
            ("1", Some(1)),
            ("0000020", Some(20)),
            ("1000000000", Some(1_000_000_000)),
            ("1000000001", None),
            ("18446744073709551616", None),
            ("+1", None),
            ("-1", None),
            (" 1", None),
            ("1 ", None),
            ("1\t", None),
            ("１", None),
        ] {
            assert_eq!(number(word), expected);
            assert_eq!(number(&format!("{}{word}", "0".repeat(8193))), expected);
        }
    }

    #[test]
    fn offer_proof_and_terms() {
        let spec: serde_json::Value = serde_json::from_slice(crate::SPEC).unwrap();
        let code: Vec<u8> = serde_json::from_value(spec["code"][0].clone()).unwrap();
        let program = wtn_zyme::compile(&code).unwrap();
        let hash = format!("sha256-{}", deals::hash(b"x"));
        let other = format!("sha256-{}", deals::hash(b"y"));
        let attempt = |fields: &str, terms: &str| {
            let mut kernel = program.kernel().unwrap();
            let mut state = State::default();
            state.event(&mut kernel, "deposit 가 100")?;
            state.event(&mut kernel, &format!("offer a 가 21 m {hash}"))?;
            state.event(&mut kernel, "join a 가 f 10 8 9 21")?;
            state.event(&mut kernel, &format!("offer {fields}"))?;
            state.event(&mut kernel, &format!("join b 가 {terms} 21"))?;
            state.finish()
        };
        let fields = format!("b 가 21 m {hash}");
        for terms in ["f 9 8 9", "f 10 7 9", "f 10 8 10"] {
            assert!(attempt(&fields, terms).is_none());
        }
        let terms = "f 10 8 9";
        for bad in [
            format!("b 가 21 m {other}"),
            format!("b 가 21 {hash}"),
            format!("b 가 21  {hash}"),
            format!("b 가 21 가 {hash}"),
            format!("b 가 21 n {hash}"),
            format!("b 가 21 m n {hash}"),
            format!("b 가 +21 m {hash}"),
            format!("b 가\t21 m {hash}"),
            format!("{fields} "),
            format!("{fields}x"),
            format!("b 가 21 m {}Z", &hash[..hash.len() - 1]),
            "b 가 21 m ".into(),
        ] {
            assert!(attempt(&bad, terms).is_none());
        }
        let same = attempt(&fields, terms).unwrap();
        assert_eq!(same.groups["f"].orders, 2);
        let changed = attempt(&format!("b 가 21 {other}"), "g 20 7 10").unwrap();
        assert_eq!(changed.groups["f"].fund.proof, hash.as_str());
        assert_eq!(changed.groups["g"].fund.proof, other.as_str());
        assert!(changed.groups["g"].fund.by.is_empty());
    }

    #[test]
    fn bounds() {
        for count in [1, 49, 50, 51, 99, 100, 101, 8192] {
            run(count, |state, raw| {
                let group = &state.groups["f"];
                assert_eq!(group.orders, count as u64);
                assert_eq!(group.counted, 19 * count as u64 - 1);
                assert_eq!(group.blocks.len(), count.div_ceil(PAGE));
                assert_eq!(state.end as usize, raw.len());
                assert!(state.accounts.is_empty());
                assert!(state.pending.is_none());
                assert!(state.proof.is_empty() && state.pair.capacity() == 0);
                for (index, block) in group.blocks.iter().enumerate() {
                    let start = block.offset as usize;
                    let input = &raw[start..start + block.length];
                    assert_eq!(block.digest, <[u8; 32]>::from(Sha256::digest(input)));
                    assert_eq!(decode(input).unwrap().len(), PAGE.min(count - index * PAGE));
                }
            })
        }
    }

    #[test]
    fn seal_mismatch() {
        run(151, |s, raw| {
            let path = std::env::temp_dir().join(format!("zyme-fund-{}.tmp", std::process::id()));
            let mut f = fs::OpenOptions::new()
                .mode(0o600)
                .create_new(true)
                .read(true)
                .write(true)
                .open(&path)
                .unwrap();
            fs::remove_file(path).unwrap();
            f.write_all(raw).unwrap();
            let g = &s.groups["f"];
            for i in [0, 1, 49, 50, 51, 100, 149, 150, 151] {
                let from = format!("a.{i:05}");
                let mut entries = g.entries(&f, &from);
                for j in i..151 {
                    assert_eq!(
                        entries.next().unwrap().unwrap().id,
                        format!("a.{j:05}").as_str()
                    );
                }
                assert!(entries.next().is_none());
            }
            f.write_all_at(b"x", g.blocks[1].offset).unwrap();
            assert!(matches!(
                g.entries(&f, "a.00050").next(),
                Some(Err((31, 0)))
            ));
            assert_eq!(g.entries(&f, "a.00100").count(), 51);
            f.set_len(g.blocks[3].offset).unwrap();
            assert!(matches!(
                g.entries(&f, "a.00150").next(),
                Some(Err((31, 0)))
            ));
        });
    }
}
