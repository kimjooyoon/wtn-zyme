impl State {
    pub fn start(queries: &[Ask<'_>]) -> Self {
        let mut state = Self::default();
        for query in queries {
            let slots = match query.op {
                2 | 7..=9 => &mut state.tracked,
                5 => {
                    for &key in &query.args {
                        state.text.insert(key.into(), None);
                    }
                    continue;
                }
                _ => continue,
            };
            for &key in &query.args {
                slots.insert(key.into(), None);
            }
        }
        state
    }

    fn wallet(&mut self, key: &str) -> Option<&mut Account> {
        if !self.accounts.contains_key(key) {
            if self.accounts.len() >= 8192 {
                return None;
            }
            self.accounts.insert(key.into(), Account::default());
        }
        self.accounts.get_mut(key)
    }

    fn record(&mut self, id: &str, c: Claim) {
        *self.phases.entry(c.phase_name()).or_default() += 1;
        if let Some(slot) = self.tracked.get_mut(id) {
            *slot = Some(c)
        }
    }

    fn given(&mut self, keys: &[&str], payer: &str, by: &str, amount: u64) -> Option<()> {
        if let [id] = keys {
            self.ids.add(id)?;
            self.record(
                id,
                Claim {
                    phase: Phase::Given,
                    payer: payer.into(),
                    by: by.into(),
                    amount,
                    offered: self.day,
                    since: self.day,
                    ..Default::default()
                },
            );
        }
        Some(())
    }

    fn release(&mut self, kernel: &mut Kernel<'_>, id: &str, mut c: Claim) -> Option<()> {
        let pay = split(kernel, &mut c.reward, c.amount, 1)?;
        self.fees += pay.fee;
        let to = &mut self.wallet(&c.by)?.purse;
        credit(to, pay.net);
        credit(to, std::mem::take(&mut c.bond));
        let day = self.day;
        let payer = self.wallet(&c.payer)?;
        payer.jobs += 1;
        payer.gross += c.amount;
        payer.last = Some(day);
        c.phase = Phase::Paid;
        c.since = day;
        c.paid_free = pay.net.free as u32;
        self.record(id, c);
        Some(())
    }

    fn finish_day(&mut self, kernel: &mut Kernel<'_>) -> Option<()> {
        self.day += 1;
        if let Some(keys) = self.due.remove(&self.day) {
            for id in keys {
                let c = self.open.remove(&id)?;
                self.release(kernel, &id, c)?;
            }
        }
        Some(())
    }

    pub fn event(&mut self, kernel: &mut Kernel<'_>, line: &str) -> Option<()> {
        let mut words = [""; 5];
        let mut count = 0;
        for word in line.split(' ') {
            if word.is_empty() {
                return None;
            }
            *words.get_mut(count)? = word;
            count += 1;
        }
        match words[..count] {
            ["deposit", who, digits, ref keys @ ..] if keys.len() <= 1 => {
                let amount = number(digits, 1)?;
                self.wallet(person(who)?)?.purse.earned += amount;
                self.issued += amount;
                self.given(keys, "", who, amount)?;
            }
            ["grant", who, digits] => {
                let amount = number(digits, 1)?;
                self.wallet(person(who)?)?.purse.free += amount;
                self.issued += amount;
            }
            ["withdraw", who, digits, ref keys @ ..] if keys.len() <= 1 => {
                let amount = number(digits, 1)?;
                split(kernel, &mut self.wallet(person(who)?)?.purse, amount, 2)?;
                self.withdrawn += amount;
                self.given(keys, who, "", amount)?;
            }
            ["pay", by, to, digits, ref keys @ ..] if by != to => {
                let amount = number(digits, 2)?;
                let paid = split(kernel, &mut self.wallet(person(by)?)?.purse, amount, 1)?;
                self.fees += paid.fee;
                credit(&mut self.wallet(person(to)?)?.purse, paid.net);
                self.given(keys, by, to, amount)?;
            }
            ["offer", id, who, digits, ref tail @ ..] => {
                let amount = number(digits, 2)?;
                let by = match tail {
                    [] => "",
                    [maker] if *maker != who && !deals::is_proof(maker) => person(maker)?,
                    _ => return None,
                };
                if self.open.len() >= 8192 {
                    return None;
                }
                self.ids.add(id)?;
                let lock = split(kernel, &mut self.wallet(person(who)?)?.purse, amount, 0)?;
                self.open.insert(
                    id.into(),
                    Claim {
                        payer: who.into(),
                        by: by.into(),
                        phase: Phase::Offered,
                        amount,
                        reward: lock.held,
                        offered: self.day,
                        since: self.day,
                        ..Default::default()
                    },
                );
            }
            ["cancel", id, who] => {
                let mut c = self.open.remove(id)?;
                if c.phase != Phase::Offered || c.payer != who {
                    return None;
                }
                let late = !c.by.is_empty()
                    && self.day > c.since
                    && self.wallet(&c.by)?.purse.sum() >= deals::bond(c.amount);
                c.phase = if late {
                    Phase::Ignored
                } else {
                    Phase::Cancelled
                };
                c.since = self.day;
                credit(&mut self.wallet(who)?.purse, std::mem::take(&mut c.reward));
                self.record(id, c);
            }
            ["claim", id, by, ref data @ ..] if data.len() <= 1 => {
                let mut c = self.open.remove(id)?;
                if c.phase != Phase::Offered || c.payer == by || !c.by.is_empty() && c.by != by {
                    return None;
                }
                if let [hex] = data {
                    if hex.len() > 8192
                        || hex.len() % 2 != 0
                        || !hex.bytes().all(|b| b.is_ascii_hexdigit())
                    {
                        return None;
                    }
                    if let Some(slot) = self.text.get_mut(id) {
                        *slot = Some(content(hex)?);
                    }
                }
                c.bond = split(kernel, &mut self.wallet(person(by)?)?.purse, c.amount, 3)?.held;
                c.by = by.into();
                c.phase = Phase::Open;
                c.since = self.day;
                self.due
                    .entry(Ledger::due(&c))
                    .or_default()
                    .insert(id.into());
                self.open.insert(id.into(), c);
            }
            ["accept", id, who] => {
                let c = self.open.remove(id)?;
                if c.phase != Phase::Open || c.payer != who {
                    return None;
                }
                if !self.due.get_mut(&Ledger::due(&c))?.remove(id) {
                    return None;
                }
                self.release(kernel, id, c)?;
            }
            ["day"] => self.finish_day(kernel)?,
            _ => return None,
        }
        Some(())
    }
}
