use crate::message;
use deals::{Ledger, Phase, Place, Purse};
use lines::Document as _;
use needs::{Document, Held, Known, Statement};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use wtn_zyme::Agent;

type Answer<T> = Result<T, String>;

fn purse(ledger: &Ledger, who: &str) -> Purse {
    ledger.purse(&Place::Person(who.into()))
}

fn proof<'a>(ledger: &Ledger, item: &Statement<'a>) -> Option<&'a str> {
    let [feature] = item.gives.as_slice() else {
        return None;
    };
    ledger.proof(feature).ok()
}

fn qualified(s: &str) -> Option<&str> {
    let (parent, n) = s.rsplit_once('.')?;
    n.parse::<u64>().ok().map(|_| parent)
}

fn description(ledger: &Ledger, who: &str) -> String {
    let mut labels = String::new();
    if let Some(similar) = ledger.like(who) {
        labels.push_str(&message(5, &[who, &similar]))
    }
    let count = ledger.lost(who);
    if count != 0 {
        labels.push_str(&message(6, &[who, &count.to_string()]))
    }
    labels
}

struct Context<'a> {
    name: &'a str,
    buyer: String,
    document: &'a Document,
    ledger: &'a Ledger,
    budget: Option<u64>,
    repeat: Option<u64>,
}

impl<'a> Context<'a> {
    fn new(name: &'a str, document: &'a Document, ledger: &'a Ledger) -> Self {
        let (buyer, budget, repeat) = document
            .get(name, |s, _| (s.by.to_owned(), s.budget, s.every))
            .unwrap_or_default();
        Self {
            name,
            buyer,
            document,
            ledger,
            budget,
            repeat,
        }
    }

    fn owns(&self) -> Answer<(Held, BTreeSet<String>)> {
        let mut held = Held::default();
        let mut phases = BTreeMap::new();
        for (key, claim) in self.ledger.called(self.name) {
            if claim.payer != self.buyer {
                continue;
            }
            let Some((parent, product)) = key.rsplit_once('.') else {
                continue;
            };
            let base = qualified(parent).unwrap_or(parent);
            if parent != base
                && (parent == self.name
                    || (base == self.name
                        && self
                            .document
                            .get(parent, |n, _| n.kind == "need" && n.by == self.buyer)
                            == Some(true)))
            {
                return Err(message(14, &[&key, parent, base]));
            }
            if base != self.name {
                continue;
            }
            phases.entry(product.to_owned()).or_insert(claim.phase);
            let current = match claim.phase {
                Phase::Paid | Phase::Open => self
                    .repeat
                    .is_none_or(|span| self.ledger.day < claim.offered.saturating_add(span)),
                Phase::Offered | Phase::Funding | Phase::Disputed => true,
                _ => false,
            };
            if current {
                self.document.get(product, |s, _| {
                    if s.kind != "product" || claim.by != s.by {
                        return;
                    }
                    held.cost += s.cost.unwrap_or_default().max(deals::least());
                    held.gives.extend(s.gives.iter().map(|s| s.to_string()));
                    if claim.phase != Phase::Paid {
                        held.takes.extend(s.takes.iter().map(|s| s.to_string()))
                    }
                });
            }
        }
        Ok((
            held,
            phases
                .into_iter()
                .filter_map(|(id, phase)| (phase == Phase::Cancelled).then_some(id))
                .collect(),
        ))
    }

    fn id(&self, sku: &str) -> String {
        let base = self.name;
        let first = format!("{base}.{sku}");
        let explicit = qualified(base).is_some();
        if !explicit && !self.ledger.has(&first) {
            return first;
        }
        let mut n = if explicit { 0u64 } else { 1 };
        loop {
            let parent = format!("{base}.{n}");
            let key = format!("{parent}.{sku}");
            if !self.ledger.has(&key)
                && self.document.get(&parent, |item, _| item.kind == "need") != Some(true)
            {
                return key;
            }
            n += 1;
        }
    }

    fn score(&self, s: &Statement<'_>, threshold: i64) -> Option<i64> {
        let price = s.cost.filter(|&n| n > 0)?;
        let check = proof(self.ledger, s).unwrap_or("");
        let mut counted = BTreeSet::new();
        let mut score = 0;
        let mut penalty =
            self.ledger.failed(s.by, s.name) as i64 + self.document.against(s.name) as i64;
        for (_, c) in self.ledger.ordered(s.by, s.name) {
            if score - penalty >= threshold {
                break;
            }
            if c.amount < price || c.proof != check || !counted.insert(c.payer.clone()) {
                continue;
            }
            if c.phase == Phase::Paid && self.document.says(&c.payer, s.name) != Some(false) {
                score += 1
            } else {
                score -= 1;
                penalty -= 1
            }
        }
        Some(score)
    }

    fn line(&self, p: &Statement<'_>) -> String {
        let id = self.id(p.name);
        let amount = p.cost.unwrap_or(0).max(deals::least());
        let mut row = format!("offer {id} {} {amount} {}", self.buyer, p.by);
        if let Some(key) = proof(self.ledger, p) {
            row.push(' ');
            row.push_str(key)
        }
        row
    }

    fn select(
        &self,
        held: &Held,
        skip: &BTreeSet<String>,
        floor: u32,
    ) -> Answer<(Vec<String>, u64)> {
        let pending = RefCell::new(Vec::new());
        let history = RefCell::new(Vec::new());
        let eligible = |p: &Statement<'_>| {
            let bond = deals::bond(p.cost.unwrap_or_default().max(deals::least()));
            let has = purse(self.ledger, p.by).sum();
            if has < bond && proof(self.ledger, p).is_none() {
                let mut reasons = pending.borrow_mut();
                if reasons.len() < 3 {
                    reasons.push(message(
                        8,
                        &[p.name, p.by, &bond.to_string(), &has.to_string()],
                    ))
                }
                return false;
            }
            if skip.contains(p.name) {
                return false;
            }
            if self.ledger.failed(p.by, p.name) > 0
                && let Some(last) = self.ledger.last_order(&self.buyer, p.by, p.name)
                && last != Phase::Paid
            {
                let detail = if last == Phase::Refuted {
                    message(9, &[p.name, &self.buyer])
                } else {
                    message(10, &[p.name, &self.buyer, &self.line(p)])
                };
                history.borrow_mut().push((last, detail));
                return false;
            }
            true
        };
        let mut raw = 0;
        let selected = needs::priced_offers_with(
            self.document,
            self.name,
            (held, &Known::default()),
            eligible,
            |s, min| self.score(s, min),
            floor,
            |p, _, price| {
                raw += price;
                self.line(p)
            },
        );
        let history = history.into_inner();
        match selected {
            Ok(plan) => {
                let mut rows: Vec<_> = plan
                    .lines
                    .into_iter()
                    .filter(|line| line.starts_with("offer ") || line.starts_with("# add "))
                    .collect();
                rows.extend(
                    history
                        .into_iter()
                        .filter_map(|(p, h)| (p != Phase::Refuted).then_some(h)),
                );
                Ok((rows, raw))
            }
            Err(error) => {
                let mut reasons = vec![error];
                reasons.extend(history.into_iter().map(|(_, reason)| reason));
                reasons.extend(pending.into_inner());
                Err(reasons.join(" "))
            }
        }
    }

    fn choose(
        &self,
        agent: &Agent,
        held: &Held,
        skip: &BTreeSet<String>,
        floor: u32,
    ) -> Answer<Vec<String>> {
        let search = |h: &Held| {
            let preferred = self.select(h, skip, floor);
            if !skip.is_empty() && preferred.is_err() {
                self.select(h, &BTreeSet::new(), floor)
            } else {
                preferred
            }
        };
        let mut chosen = search(held);
        if !held.takes.is_empty() {
            let retained = Held {
                cost: held.cost,
                ..Held::default()
            };
            if let Ok(alternate) = search(&retained)
                && chosen.as_ref().ok().is_none_or(|p| p.1 > alternate.1)
            {
                chosen = Ok(alternate)
            }
        }
        let (rows, _) = chosen?;
        if let Some(cap) = self.budget {
            let total = u128::from(held.cost)
                + u128::from(price(agent, self.ledger, &self.buyer, &rows)?[0]);
            if total > cap.into() {
                if floor == 0
                    && deals::least() > 1
                    && let Ok(other) = self.choose(agent, held, skip, deals::least() as u32)
                {
                    return Ok(other);
                }
                return Err(message(
                    12,
                    &[&total.to_string(), &self.buyer, &cap.to_string()],
                ));
            }
        }
        if self.repeat.is_some() {
            for row in &rows {
                if let Some(offer) = row.strip_prefix("offer ")
                    && let Some(check) = offer.split(' ').nth(4)
                {
                    return Err(message(13, &[check]));
                }
            }
        }
        Ok(rows)
    }
}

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
