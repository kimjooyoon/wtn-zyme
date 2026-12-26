use crate::{PAGE, R};
use deals::{Fund, Purse};
use lines::Name;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs::File, os::unix::fs::FileExt};
use wtn_zyme::Kernel;

const _: () = assert!(PAGE > 0 && PAGE <= u64::BITS as usize);

#[path = "maturity.rs"]
mod maturity;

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
    proof: Name,
    raw: Name,
}

pub struct Group {
    pub fund: Fund,
    pub counted: u64,
    mixed_counted: u64,
    pub orders: u64,
    blocks: Vec<Block>,
    phase: &'static str,
}

#[derive(Default)]
pub struct State {
    accounts: BTreeMap<Name, Purse>,
    pub groups: BTreeMap<Name, Group>,
    pub active: BTreeMap<Name, Name>,
    current: Name,
    last: Name,
    pending: Option<Offer>,
    pub day: u64,
    suffix: u64,
    mixed: u64,
    end: u64,
    offset: u64,
    hash: Sha256,
}

fn number(s: &str) -> Option<u64> {
    if !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok().filter(|v| (1..=1_000_000_000).contains(v))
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
    pub fn start(_: &[&str]) -> Self {
        Self::default()
    }
    fn seal(&mut self) -> Option<()> {
        if self.end == self.offset {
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
        Some(self)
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
            let purse = self.accounts.get_mut(who)?;
            let &[1, free, left, counted] = kernel
                .apply(&[purse.free, purse.earned, offer.amount, earned])
                .ok()?
            else {
                return None;
            };
            *purse = Purse { free, earned: left };
            let fund = Fund {
                target,
                closes,
                due,
                proof: offer.proof,
                by: offer.by,
                right: None,
            };
            if key != self.current {
                if self.groups.len() >= 8192 || self.groups.contains_key(key) {
                    return None;
                }
                self.seal()?;
                self.current = known(key, 500)?.into();
                self.active
                    .insert(format!("{closes:010} {key}").into(), self.current.clone());
                self.groups.insert(
                    self.current.clone(),
                    Group {
                        fund: fund.clone(),
                        orders: 0,
                        counted: 0,
                        mixed_counted: 0,
                        blocks: Vec::new(),
                        phase: "funding",
                    },
                );
            }
            let group = self.groups.get_mut(key)?;
            if group.fund != fund {
                return None;
            }
            if offer.amount != earned {
                self.mixed |= 1u64 << (group.orders % PAGE as u64);
                group.mixed_counted += counted;
            }
            group.counted += counted;
            group.orders += 1;
            self.last = offer.id;
            for part in [offer.raw.as_str(), line] {
                self.hash.update(part.as_bytes());
                self.hash.update(b"\n");
                self.end += part.len() as u64 + 1;
            }
            if group.orders.is_multiple_of(PAGE as u64) {
                self.seal()?;
            }
        } else if self.suffix != 0 || (!self.current.is_empty() && !line.starts_with("offer ")) {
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
        } else if line.starts_with("offer ") {
            let (id, who, n, by, proof) =
                if let Some(["offer", id, who, n, by, proof]) = parse(line) {
                    (id, who, n, known(by, 100)?, proof)
                } else {
                    let ["offer", id, who, n, proof] = parse(line)? else {
                        return None;
                    };
                    (id, who, n, "", proof)
                };
            let sha = proof.strip_prefix("sha256-")?;
            if sha.len() != 64
                || !sha
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                || id <= self.last.as_str()
                || by == who
            {
                return None;
            }
            self.pending = Some(Offer {
                id: known(id, 500)?.into(),
                payer: known(who, 100)?.into(),
                amount: number(n)?,
                by: by.into(),
                proof: proof.into(),
                raw: line.into(),
            });
        } else {
            if !self.current.is_empty() {
                return None;
            }
            let [op, who, n] = parse(line)?;
            let amount = number(n)?;
            let wallet = self.accounts.entry(known(who, 100)?.into()).or_default();
            match op {
                "grant" => wallet.free += amount,
                "deposit" => wallet.earned += amount,
                _ => return None,
            }
            if self.accounts.len() > 8192 {
                return None;
            }
            self.end += line.len() as u64 + 1;
            self.offset = self.end;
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
