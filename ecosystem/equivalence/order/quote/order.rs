fn entries(rows: &[String]) -> impl Iterator<Item = (&str, u64, &str, bool)> {
    rows.iter().filter_map(|s| {
        let mut fields = s.strip_prefix("offer ")?.split(' ');
        let amount = fields.nth(2)?.parse().ok()?;
        let seller = fields.next()?;
        let last = fields.next().unwrap_or(seller);
        Some((s.as_str(), amount, seller, deals::is_proof(last)))
    })
}

fn price(agent: &Agent, ledger: &Ledger, buyer: &str, rows: &[String]) -> Answer<[u64; 7]> {
    let p = purse(ledger, buyer);
    let mut input = vec![0; 4];
    input.extend(p.earned.to_le_bytes());
    input.extend(p.sum().to_le_bytes());
    let mut n = 0u32;
    for (_, amount, _, proof) in entries(rows) {
        input.extend(amount.to_le_bytes());
        input.push(proof.into());
        n += 1;
    }
    input[..4].copy_from_slice(&n.to_le_bytes());
    let out = agent.packed(68, &input).map_err(|_| String::new())?;
    let (words, tail) = out.as_chunks::<8>();
    if words.len() != 7 || !tail.is_empty() {
        return Err(String::new());
    }
    Ok(std::array::from_fn(|i| u64::from_le_bytes(words[i])))
}

pub struct Order {
    name: String,
    buyer: String,
    rows: Vec<String>,
}

impl Order {
    pub fn plan(agent: &Agent, doc: &Document, ledger: &Ledger, name: &str) -> Answer<Self> {
        let market = Context::new(name, doc, ledger);
        let rows = market
            .owns()
            .and_then(|(completed, removed)| market.choose(agent, &completed, &removed, 0))
            .map_err(|mut reason| {
                if reason.contains("not a need") || reason.contains("nothing is called") {
                    reason.push_str(&message(11, &[]))
                }
                reason
            })?;
        if !rows.iter().any(|r| r.starts_with("offer ")) {
            let notices = rows
                .iter()
                .map(|line| format!("; {line}"))
                .collect::<String>();
            return Err(message(1, &[name, &notices]));
        }
        Ok(Self {
            name: name.to_owned(),
            buyer: market.buyer,
            rows,
        })
    }

    fn warnings(&self, ledger: &Ledger) -> Vec<String> {
        let mut warnings = Vec::new();
        let mut combined = BTreeMap::<&str, (u64, u128)>::new();
        for (line, amount, seller, _) in entries(&self.rows) {
            let hint = description(ledger, seller);
            if !hint.is_empty() {
                warnings.push(hint)
            }
            if line.split(' ').count() == 5 {
                let e = combined.entry(seller).or_default();
                e.0 += 1;
                e.1 += u128::from(deals::bond(amount));
            }
        }
        for (maker, (count, total)) in combined {
            let has = u128::from(purse(ledger, maker).sum());
            if count > 1 && total > has {
                warnings.push(message(
                    7,
                    &[
                        maker,
                        &count.to_string(),
                        &total.to_string(),
                        &has.to_string(),
                        &(total - has).to_string(),
                    ],
                ))
            }
        }
        warnings
    }

    fn verify(&self, ledger: &Ledger, amounts: &[u64; 7]) -> Answer<()> {
        let [cost, stake, balance, shortfall, ..] = *amounts;
        if shortfall > 0 {
            let (c, s, b) = (cost.to_string(), stake.to_string(), balance.to_string());
            return Err(if stake == 0 {
                message(2, &[&c, &self.buyer, &b])
            } else {
                message(3, &[&c, &s, &self.buyer, &b])
            });
        }
        for (row, _, seller, _) in entries(&self.rows) {
            if deals::is_proof(seller) && row.split(' ').count() == 5 {
                return Err(message(4, &[seller]));
            }
            ledger.check(row)?;
        }
        Ok(())
    }

    fn token(&self, ledger: &Ledger, amounts: &[u64; 7]) -> String {
        let spend = if amounts[4] == 0 {
            purse(ledger, &self.buyer).free
        } else {
            amounts[5]
        };
        let mut content = format!("wtn quote v2\n{spend}\n");
        content.push_str(&self.rows.join("\n"));
        deals::hash(content.as_bytes())
    }

    pub fn quote(&self, agent: &Agent, ledger: &Ledger) -> Answer<Value> {
        let parts = price(agent, ledger, &self.buyer, &self.rows)?;
        let [cost, stake, balance, shortfall, possible, free, earned] = parts;
        let refused = self.verify(ledger, &parts).err();
        let token = refused.is_none().then(|| self.token(ledger, &parts));
        let buy = token
            .as_ref()
            .map(|key| format!("buy {} if={key}", self.name));
        let spend = (possible != 0).then(|| json!({"free":free,"earned":earned}));
        Ok(
            json!({"payer":self.buyer,"offers":self.rows,"need":self.name,"cost":cost,"stake":stake,"balance":balance,"shortfall":shortfall,"warnings":self.warnings(ledger),"refused":refused,"spend":spend,"quote_id":token,"buy":buy}),
        )
    }

    pub fn buy(
        &self,
        agent: &mut Agent,
        store: &mut lines::Store<Ledger>,
        expected: Option<&str>,
    ) -> Answer<String> {
        let statements = self.rows.join("\n");
        store.add_if(&statements, |state| {
            let parts = price(agent, state, &self.buyer, &self.rows)?;
            if expected.is_some_and(|saved| saved != self.token(state, &parts)) {
                return Err(message(0, &[&self.name]));
            }
            self.verify(state, &parts)?;
            for (proposal, _, _, _) in entries(&self.rows) {
                crate::host::attest(agent, state, proposal)?;
            }
            Ok(())
        })?;
        let ledger = store.read()?;
        let mut reply = Vec::new();
        for row in &self.rows {
            let text = match row.strip_prefix("offer ") {
                Some(line) => format!(
                    "offered {line}{}",
                    description(ledger, line.split(' ').nth(3).unwrap_or_default())
                ),
                None => row.clone(),
            };
            reply.push(text)
        }
        Ok(json!(reply).to_string())
    }
}
