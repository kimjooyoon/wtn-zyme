use super::R;
use super::wire::{Batch, OUTPUT};
use deals::Ledger;
use lines::{Document, Name, Signer, Store, Text};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::{env, io::Read};

pub struct History<const TRACK: bool> {
    pub ledger: Ledger,
    observed: Vec<Name>,
}

impl<const TRACK: bool> Document for History<TRACK> {
    const SOURCE: &'static str = Ledger::SOURCE;
    const VALIDATES_ON_ADD: bool = Ledger::VALIDATES_ON_ADD;
    const LONGEST_LINE: usize = Ledger::LONGEST_LINE;

    fn new(text: Text) -> Self {
        Self {
            ledger: Ledger::new(text),
            observed: Vec::new(),
        }
    }

    fn text(&mut self) -> &mut Text {
        self.ledger.text()
    }
    fn check(&self, line: &str) -> Result<(), String> {
        self.ledger.check(line)
    }
    fn signer<'a>(&self, line: &'a str) -> Signer<'a> {
        self.ledger.signer(line)
    }
    fn settle(&mut self) {
        self.ledger.settle()
    }

    fn add(&mut self, at: u64, line: &str) -> Result<(), String> {
        if !TRACK {
            return self.ledger.add(at, line);
        }
        let planned = match line.split_whitespace().next() {
            Some("day") => self.ends(false),
            Some("season") => self.ends(true),
            _ => Vec::new(),
        };
        let marker = self.ledger.phase_marker();
        self.ledger.add(at, line)?;
        let mut changed = self.ledger.phase_ids_since(&marker).unwrap_or(planned);
        changed.dedup();
        for id in changed {
            if self.ledger.find(&id).is_some_and(|row| row.phase.is_over()) {
                self.observed.push(id)
            }
        }
        Ok(())
    }
}

impl<const TRACK: bool> History<TRACK> {
    fn ends(&mut self, season: bool) -> Vec<Name> {
        let ledger = &mut self.ledger;
        let mut ids = Vec::new();
        if season {
            ledger.settle();
            ids.extend(
                ledger
                    .list("offers", "")
                    .filter(|(_, id, claim)| claim.reward.free > 0 && ledger.fund_of(id).is_none())
                    .map(|(_, id, _)| id),
            );
        } else {
            ids.extend(
                ledger
                    .list("due", "")
                    .take_while(|(_, _, claim)| Ledger::due(claim) == ledger.day + 1)
                    .map(|(_, id, _)| id),
            );
            if ids.len() >= 1024 {
                let active: u64 = ledger
                    .phase_totals()
                    .into_iter()
                    .filter(|(label, _)| {
                        matches!(
                            *label,
                            "offered" | "disputed" | "doubted" | "open" | "funding"
                        )
                    })
                    .map(|(_, n)| n)
                    .sum();
                if active <= 2 * ids.len() as u64 {
                    ids.sort_unstable()
                }
            }
        }
        for (deadline, name) in ledger.live_funds("") {
            if !season
                && deadline
                    .split_once(' ')
                    .and_then(|(n, _)| n.parse::<u64>().ok())
                    .is_none_or(|d| d > ledger.day + 1)
            {
                break;
            }
            ids.extend(
                ledger
                    .fund_orders(&name, "")
                    .filter(|(_, c)| !c.phase.is_over() && (!season || c.reward.free > 0))
                    .map(|(id, _)| id),
            );
        }
        ids
    }

    pub fn order(&self) -> R<&[Name]> {
        if !TRACK {
            return Ok(&[]);
        }
        let finished: u64 = self
            .ledger
            .phase_totals()
            .into_iter()
            .filter(|(key, _)| {
                matches!(
                    *key,
                    "paid" | "given" | "ignored" | "cancelled" | "refuted" | "lapsed"
                )
            })
            .map(|(_, n)| n)
            .sum();
        if self.observed.len() as u64 != finished {
            return Err((31, 0));
        }
        Ok(&self.observed)
    }
}

fn opened(path: &Path) -> R<File> {
    let err = |_| (11, 0);
    let meta = path.symlink_metadata().map_err(err)?;
    if !meta.is_file()
        || meta.nlink() != 1
        || meta.mode() & 0o077 != 0
        || meta.len() > OUTPUT as u64
    {
        return Err((18, 0));
    }
    let file = File::open(path).map_err(err)?;
    file.lock_shared().map_err(err)?;
    let after = file.metadata().map_err(err)?;
    if (meta.dev(), meta.ino(), meta.len()) != (after.dev(), after.ino(), after.len()) {
        return Err((31, 0));
    }
    Ok(file)
}

pub struct Scope {
    pub input: File,
    _needs: File,
}

impl Scope {
    pub fn load<const TRACK: bool>(batch: &Batch<'_>) -> R<(Self, Store<History<TRACK>>)> {
        let err = |_| (11, 0);
        let root = env::current_dir().map_err(err)?;
        let tmp = env::temp_dir().canonicalize().map_err(err)?;
        if root.parent() != Some(tmp.as_path())
            || !root
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.starts_with("zyme-settle-"))
            || root.metadata().map_err(err)?.mode() & 0o077 != 0
            || fs::read_dir(&root).map_err(err)?.count() != 2
        {
            return Err((18, 0));
        }
        let mut needs = opened(&root.join("market.needs"))?;
        let path = root.join("market.deals");
        let input = opened(&path)?;
        let mut hash = Sha256::new();
        let mut chunk = [0u8; 8192];
        loop {
            let count = needs.read(&mut chunk).map_err(err)?;
            if count == 0 {
                break;
            }
            hash.update(&chunk[..count]);
        }
        if lines::to_hex(&hash.finalize()) != batch.needs {
            return Err((31, 0));
        }
        let store = Store::with_keys(path.to_str().ok_or((11, 0))?, root.join("keys"));
        Ok((
            Self {
                input,
                _needs: needs,
            },
            store,
        ))
    }
}

pub struct Prefixes {
    pub end: u64,
    pub hash: String,
    points: BTreeMap<u64, (u64, String)>,
}

impl Prefixes {
    pub fn build(file: &File, requests: &BTreeSet<u64>) -> R<Self> {
        let mut hash = Sha256::new();
        let mut points = BTreeMap::new();
        let mut wanted = requests.iter().copied().peekable();
        let mut before = 0;
        let mut point = |at: u64, h: &Sha256| {
            while let Some(key) = wanted.next_if(|n| *n <= at) {
                let item = if key == at {
                    (at, lines::to_hex(&h.clone().finalize()))
                } else {
                    (before, String::new())
                };
                points.insert(key, item);
            }
            before = at;
        };
        let text = Text::File(file.try_clone().map_err(|_| (11, 0))?);
        let end = text
            .lines(0..u64::MAX, |at, row| {
                point(at, &hash);
                hash.update(at.to_le_bytes());
                hash.update(row.as_bytes());
            })
            .map_err(|_| (11, 0))?;
        if file.metadata().map_err(|_| (11, 0))?.len() != end {
            return Err((31, 0));
        }
        point(end, &hash);
        Ok(Self {
            end,
            hash: lines::to_hex(&hash.finalize()),
            points,
        })
    }

    pub fn get(&self, bytes: u64) -> R<(u64, &str)> {
        if bytes >= self.end {
            return Ok((self.end, &self.hash));
        }
        self.points
            .get(&bytes)
            .map(|(n, h)| (*n, h.as_str()))
            .ok_or((31, 0))
    }
}
