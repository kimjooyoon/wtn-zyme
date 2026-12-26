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
