use super::{Block, Entry, Group, State, known, parse};
use deals::Right;
use lines::Name;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeSet, VecDeque},
    fs::File,
    os::unix::fs::FileExt,
};
use wtn_zyme::Kernel;

struct Hit {
    key: Name,
    page: usize,
    mask: u64,
    owner: bool,
    earned: u64,
}

impl Hit {
    fn available(&self, g: &Group) -> bool {
        let block = &g.blocks[self.page];
        self.mask & (block.cancelled | block.paid) == 0
    }
}

struct Loaded {
    key: Name,
    page: usize,
    offset: u64,
    entries: Vec<Entry>,
    last: usize,
}

impl Loaded {
    fn contains(&self, id: &str) -> bool {
        let (Some(first), Some(last)) = (self.entries.first(), self.entries.last()) else {
            return false;
        };
        first.id.as_str() <= id && id <= last.id.as_str()
    }

    fn lookup(&mut self, id: &str, who: &str) -> Option<Hit> {
        let i = if self.entries.get(self.last)?.id == id {
            self.last
        } else if self.entries.get(self.last + 1).is_some_and(|e| e.id == id) {
            self.last + 1
        } else {
            self.entries
                .binary_search_by(|e| e.id.as_str().cmp(id))
                .ok()?
        };
        self.last = i;
        let entry = &self.entries[i];
        Some(Hit {
            key: self.key.clone(),
            page: self.page,
            mask: 1u64 << i,
            owner: entry.payer == who,
            earned: entry.earned,
        })
    }
}

include!("maturity/pages.rs");
struct Post<'a> {
    pages: Pages<'a>,
    requests: BTreeSet<(Name, Name)>,
    expired: bool,
}

impl Post<'_> {
    fn event(
        &mut self,
        s: &mut State,
        book: &mut Kernel<'_>,
        rights: &mut Decisions<'_, '_>,
        line: &str,
    ) -> Option<()> {
        if line == "day" {
            s.day += 1;
        } else if line == "season" {
            if !self.expired {
                for g in s.groups.values_mut() {
                    if s.day < g.fund.ends() {
                        g.expire()?;
                    }
                }
                self.expired = true;
            }
        } else if let Some(["cancel", id, who]) = parse(line) {
            let hit = self.pages.find(s, id, who)?;
            let g = s.groups.get_mut(&hit.key)?;
            let flags = [false, false, hit.available(g), hit.owner, false];
            if g.decide(rights, s.day, flags)?[3] != 1 {
                return None;
            }
            g.cancel(book, &hit)?;
        } else if let Some(["reserve", key, who, request]) = parse(line) {
            let who: Name = known(who, 100)?.into();
            let request: Name = known(request, 500)?.into();
            if !self.requests.insert((who.clone(), request.clone())) {
                return None;
            }
            let g = s.groups.get_mut(key)?;
            let maker = g.fund.by.is_empty() || g.fund.by == who;
            let independent = match (s.accounts.get(&who), &s.index) {
                (None, _) => true,
                (Some((_, actor)), Some(index)) => index.independent(g, *actor),
                (Some(_), None) => self.pages.independent(key, g, &who)?,
            };
            if g.decide(rights, s.day, [maker, independent, false, false, false])?[2] != 1 {
                return None;
            }
            g.fund.right = Some(Right {
                maker: who,
                request,
                day: s.day,
                orders: g.orders,
                counted: g.counted,
            });
        } else {
            let [op, id, who, content] = parse(line)?;
            let hit = self.pages.find(s, id, who)?;
            let g = s.groups.get(&hit.key)?;
            let maker = g.fund.right.as_ref().is_some_and(|r| r.maker == who);
            let valid = match op {
                "prove" => check(content, &g.fund.proof)?,
                "reuse" => {
                    let other = self.pages.find(s, content, who)?;
                    let source = s.groups.get(&other.key)?;
                    source.blocks[other.page].paid & other.mask != 0
                        && source.fund.proof == g.fund.proof
                        && source.fund.right.as_ref().is_some_and(|r| r.maker == who)
                }
                _ => return None,
            };
            if g.decide(
                rights,
                s.day,
                [maker, false, hit.available(g), false, valid],
            )?[4]
                != 1
            {
                return None;
            }
            s.groups.get_mut(&hit.key)?.blocks[hit.page].paid |= hit.mask;
        }
        Some(())
    }
}

impl State {
    pub fn has_post(&self) -> bool {
        self.suffix != 0
    }

    pub fn post(
        &mut self,
        file: &File,
        book: &mut Kernel<'_>,
        rights: &mut Kernel<'_>,
    ) -> Option<()> {
        let mut decisions = Decisions {
            kernel: rights,
            last: None,
        };
        let mut ends = Vec::new();
        if self.index.is_none() {
            ends.reserve(self.groups.len());
            for (name, g) in &self.groups {
                ends.push((g.blocks.last()?.last.clone(), name.clone()));
            }
            ends.sort_unstable();
        }
        let mut post = Post {
            pages: Pages {
                file,
                ends,
                ready: VecDeque::new(),
                raw: Vec::new(),
            },
            requests: BTreeSet::new(),
            expired: false,
        };
        let mut hash = Sha256::new();
        let mut buf = [0u8; 16384];
        let mut part = Vec::new();
        let mut pos = 0;
        while pos < self.suffix {
            let size = (self.suffix - pos).min(buf.len() as u64) as usize;
            let raw = &mut buf[..size];
            file.read_exact_at(raw, self.end + pos).ok()?;
            hash.update(&*raw);
            pos += size as u64;
            for fragment in raw.split_inclusive(|&b| b == b'\n') {
                if part.len() + fragment.len() > deals::LINE_BYTES + 1 {
                    return None;
                }
                part.extend_from_slice(fragment);
                if let Some(line) = part.strip_suffix(b"\n") {
                    post.event(self, book, &mut decisions, std::str::from_utf8(line).ok()?)?;
                    part.clear();
                }
            }
        }
        if !part.is_empty() || hash.finalize() != self.hash.finalize_reset() {
            return None;
        }
        self.suffix = 0;
        self.active.clear();
        for (name, g) in &mut self.groups {
            let [open, reserved, _, _, _, visible] =
                g.decide(&mut decisions, self.day, [false; 5])?;
            g.phase = if open == 1 {
                "funding"
            } else if reserved == 1 {
                "offered"
            } else if g.fund.right.is_some() {
                "ignored"
            } else {
                g.orders = 0;
                g.counted = 0;
                "cancelled"
            };
            if visible == 1 {
                self.active
                    .insert(format!("{:010} {name}", g.fund.ends()).into(), name.clone());
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io::Write, os::unix::fs::OpenOptionsExt};

    #[test]
    fn exact_hit_and_current_owner() {
        let mut loaded = Loaded {
            key: "f".into(),
            page: 2,
            offset: 600,
            entries: (0..crate::PAGE)
                .map(|i| Entry {
                    id: format!("a{:03}", 2 * i).into(),
                    payer: if i % 2 == 0 { "p" } else { "q" }.into(),
                    amount: i as u64 + 2,
                    earned: i as u64 + 2,
                    free: 0,
                    phase: "funding",
                })
                .collect(),
            last: 0,
        };
        assert!(!loaded.contains("a"));
        assert!(!loaded.contains("b"));
        let ids = 0..crate::PAGE;
        for i in ids.clone().chain(ids.rev()) {
            let id = format!("a{:03}", 2 * i);
            assert!(loaded.contains(&id));
            for who in ["p", "q", "m"] {
                let hit = loaded.lookup(&id, who).unwrap();
                assert_eq!(hit.key, "f");
                assert_eq!((hit.page, hit.mask, hit.earned), (2, 1 << i, i as u64 + 2));
                assert_eq!(hit.owner, who == if i % 2 == 0 { "p" } else { "q" });
            }
            let gap = format!("a{:03}", 2 * i + 1);
            assert_eq!(loaded.contains(&gap), i + 1 < crate::PAGE);
            assert!(loaded.lookup(&gap, "p").is_none());
        }
    }

    #[test]
    fn every_argument_participates_in_the_decision() {
        let post: serde_json::Value = serde_json::from_slice(crate::MATURITY).unwrap();
        let code: Vec<u8> = serde_json::from_value(post["code"].clone()).unwrap();
        let plan = wtn_zyme::compile(&code).unwrap();
        let mut gate = plan.kernel().unwrap();
        let mut raw = plan.kernel().unwrap();
        let mut rights = Decisions {
            kernel: &mut gate,
            last: None,
        };
        let base = [1, 2, 4, 1, 34, 34, 1, 1, 1, 1, 1];
        for i in 0..base.len() {
            for value in [0, 1, 2, 3, 4, 33, 34, 35, u64::MAX] {
                let mut args = base;
                args[i] = value;
                let expected = raw.apply(&args).ok().and_then(|v| v.try_into().ok());
                assert_eq!(rights.apply(args), expected);
                assert_eq!(rights.apply(args), expected);
                assert_eq!(rights.last.map(|(key, _)| key), Some(args));
            }
        }
    }

    fn run(mutation: u8) {
        let base: serde_json::Value = serde_json::from_slice(crate::SPEC).unwrap();
        let post: serde_json::Value = serde_json::from_slice(crate::MATURITY).unwrap();
        let ledger: Vec<u8> = serde_json::from_value(base["code"][0].clone()).unwrap();
        let rights: Vec<u8> = serde_json::from_value(post["code"].clone()).unwrap();
        let a = wtn_zyme::compile(&ledger).unwrap();
        let b = wtn_zyme::compile(&rights).unwrap();
        let mut book = a.kernel().unwrap();
        let mut gate = b.kernel().unwrap();
        let mut s = State::default();
        let mut raw = Vec::new();
        let hash = deals::hash(b"x");
        let mut add = |line: &str| {
            s.event(&mut book, line).unwrap();
            writeln!(&mut raw, "{line}").unwrap();
        };
        add("deposit p 20000");
        for i in 0..151 {
            add(&format!("offer a{i:03} p 21 sha256-{hash}"));
            add(&format!("join a{i:03} p f 10 2 4 21"));
        }
        for cmd in [
            "cancel a049 p",
            "cancel a050 p",
            "reserve f m r",
            "prove a099 m 78",
            "reuse a100 m a099",
            "reuse a150 m a100",
            "day",
            "day",
            "day",
            "day",
        ] {
            add(cmd);
        }
        let path = std::env::temp_dir().join(format!("zyme-maturity-{}.tmp", std::process::id()));
        let mut file = fs::OpenOptions::new()
            .mode(0o600)
            .create_new(true)
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        fs::remove_file(path).unwrap();
        file.write_all(&raw).unwrap();
        assert_eq!(s.suffix + s.end, raw.len() as u64);
        match mutation {
            1 => file
                .write_all_at(
                    b"z",
                    s.end + "cancel a049 p\ncancel a050 p\nreserve f m ".len() as u64,
                )
                .unwrap(),
            2 => file
                .write_all_at(b"z", s.groups["f"].blocks[2].offset)
                .unwrap(),
            3 => file.set_len(raw.len() as u64 - 1).unwrap(),
            _ => {}
        }
        let result = s.post(&file, &mut book, &mut gate);
        if mutation != 0 {
            assert!(result.is_none());
            return;
        }
        result.unwrap();
        let s = s.finish().unwrap();
        assert!(s.active.is_empty() && s.accounts.is_empty());
        let group = &s.groups["f"];
        assert_eq!((group.orders, group.counted), (149, 149 * 19));
        assert_eq!(group.blocks.len(), 4);
        for start in [0, 1, 48, 49, 50, 51, 98, 99, 100, 101, 149, 150, 151] {
            let cursor = format!("a{start:03}");
            let mut rest = group.entries(&file, &cursor);
            for i in start..151 {
                let e = rest.next().unwrap().unwrap();
                let expected = match i {
                    49 | 50 => "cancelled",
                    99 | 100 | 150 => "paid",
                    _ => "ignored",
                };
                assert_eq!(e.phase, expected);
                assert_eq!((e.amount, e.free, e.earned), (21, 0, 0));
            }
            assert!(rest.next().is_none());
        }
    }

    #[test]
    fn post_revisions_and_partial_blocks() {
        for change in 0..=3 {
            run(change);
        }
    }
}
