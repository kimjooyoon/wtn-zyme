include!("../settlement/ledger.rs");

pub struct Index {
    digest: Sha256,
    pending: BTreeSet<u64>,
    pub heads: Prefixes,
    pub scanned: u64,
    source: Text,
}

impl Index {
    pub fn start(f: &File, limits: BTreeSet<u64>, growth: u64) -> R<Self> {
        let end = f.metadata().map_err(|_| (11, 0))?.len();
        if end + growth > OUTPUT as u64 {
            return Err((4, 0));
        }
        let digest = Sha256::new();
        let source = Text::File(f.try_clone().map_err(|_| (11, 0))?);
        if growth == 0 {
            return Ok(Self {
                digest,
                heads: Prefixes::build(f, &limits)?,
                pending: BTreeSet::new(),
                scanned: end,
                source,
            });
        }
        let mut index = Self {
            digest,
            pending: limits,
            heads: Prefixes {
                points: BTreeMap::new(),
                end: 0,
                hash: String::new(),
            },
            scanned: 0,
            source,
        };
        index.scan(end, None)?;
        Ok(index)
    }

    fn scan(&mut self, end: u64, expected: Option<&str>) -> R<()> {
        let begin = self.heads.end;
        let mut valid = expected.is_none();
        let next = self
            .source
            .lines(begin..end, |at, row| {
                if let Some(event) = expected {
                    valid = at == begin && row == event;
                }
                self.heads.point(&mut self.pending, &self.digest, at);
                self.digest.update(at.to_le_bytes());
                self.digest.update(row.as_bytes());
            })
            .map_err(|_| (11, 0))?;
        if next != end || !valid {
            return Err((31, 0));
        }
        self.heads.point(&mut self.pending, &self.digest, end);
        self.heads.hash = lines::to_hex(&self.digest.clone().finalize());
        self.scanned += end - begin;
        Ok(())
    }

    pub fn retain(&mut self) {
        let at = self.heads.end;
        self.heads
            .points
            .entry(at)
            .or_insert_with(|| (at, self.heads.hash.clone()));
    }

    pub fn advance(&mut self, line: &str) -> R<()> {
        let next = self.heads.end + line.len() as u64 + 1;
        self.scan(next, Some(line))
    }
}

impl Prefixes {
    fn point(&mut self, pending: &mut BTreeSet<u64>, digest: &Sha256, at: u64) {
        while let Some(&key) = pending.first().filter(|key| **key <= at) {
            pending.pop_first();
            let point = if at == key {
                (at, lines::to_hex(&digest.clone().finalize()))
            } else {
                (self.end, String::new())
            };
            self.points.insert(key, point);
        }
        self.end = at;
    }
}

impl Scope {
    pub fn stamp(&self, end: u64) -> R<()> {
        let current = fs::symlink_metadata("market.deals").map_err(|_| (31, 0))?;
        let input = self.input.metadata().map_err(|_| (31, 0))?;
        if !current.is_file()
            || current.nlink() != 1
            || current.mode() & 0o077 != 0
            || (input.dev(), input.ino(), end) != (current.dev(), current.ino(), current.len())
        {
            return Err((31, 0));
        }
        Ok(())
    }
}

impl<const TRACK: bool> History<TRACK> {
    fn answer(&self, name: &str, arg: &str) -> Result<lines::Value, String> {
        let Some(q) = deals::TOOL.questions.iter().find(|q| q.name == name) else {
            return Err(String::new());
        };
        (q.answer)(&self.ledger, arg)
    }

    pub const VIEW: lines::Tool<Self> = lines::Tool {
        name: "3",
        statement: String::new,
        questions: &[
            lines::Question::new("audit", "", "", |d, s| d.answer("audit", s)),
            lines::Question::new("balance", "1", "", |d, s| d.answer("balance", s)),
            lines::Question::new("claim", "2", "", |d, s| d.answer("claim", s)),
            lines::Question::new("usage", "1", "", |d, s| d.answer("usage", s)),
        ],
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Index {
        Index {
            source: Text::Memory("1\n22\n333\n4444\n".into()),
            digest: Sha256::new(),
            heads: Prefixes {
                end: 0,
                hash: String::new(),
                points: BTreeMap::new(),
            },
            pending: (0..=15).collect(),
            scanned: 0,
        }
    }

    #[test]
    fn boundaries() {
        let mut index = sample();
        let mut rows = vec![(0, lines::to_hex(&Sha256::digest([])))];
        for (end, line) in [(2, "1"), (5, "22"), (9, "333"), (14, "4444")] {
            index.scan(end, Some(line)).unwrap();
            index.retain();
            let mut h = Sha256::new();
            index
                .source
                .lines(0..end, |at, row| {
                    h.update(at.to_le_bytes());
                    h.update(row);
                })
                .unwrap();
            rows.push((end, lines::to_hex(&h.finalize())));
            for limit in 0..=15 {
                let (before, hash) = rows.iter().rev().find(|r| r.0 <= limit).unwrap();
                let (actual, key) = index.heads.get(limit).unwrap();
                assert_eq!(actual, *before);
                if actual == limit || limit >= end {
                    assert_eq!(key, hash)
                }
            }
            assert_eq!(index.scanned, end)
        }
    }

    #[test]
    fn reject_unconfirmed_suffix() {
        assert_eq!(sample().scan(1, None), Err((31, 0)));
        assert_eq!(sample().scan(2, Some("0")), Err((31, 0)));
        assert_eq!(sample().scan(5, Some("1")), Err((31, 0)));
        assert_eq!(sample().scan(15, None), Err((31, 0)));
    }
}
