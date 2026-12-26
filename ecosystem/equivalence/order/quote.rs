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

include!("quote/order.rs");
