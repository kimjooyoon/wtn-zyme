use crate::{codec::Ask, index::Ids};
use deals::{Claim, Ledger, Phase, Purse};
use lines::Name;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use wtn_zyme::Kernel;

#[derive(Default)]
struct Account {
    purse: Purse,
    jobs: u64,
    gross: u64,
    last: Option<u64>,
}

#[derive(Default)]
pub struct State {
    pub day: u64,
    ids: Ids,
    accounts: BTreeMap<Name, Account>,
    open: BTreeMap<Name, Claim>,
    due: BTreeMap<u64, BTreeSet<Name>>,
    tracked: BTreeMap<Name, Option<Claim>>,
    text: BTreeMap<Name, Option<String>>,
    phases: BTreeMap<&'static str, u64>,
    issued: u64,
    withdrawn: u64,
    fees: u64,
}

struct Split {
    held: Purse,
    net: Purse,
    fee: u64,
}

fn split(kernel: &mut Kernel<'_>, source: &mut Purse, amount: u64, mode: u64) -> Option<Split> {
    let &[1, free, earned, hf, he, nf, ne, fee] = kernel
        .apply(&[source.free, source.earned, amount, mode])
        .ok()?
    else {
        return None;
    };
    *source = Purse { free, earned };
    Some(Split {
        held: Purse {
            free: hf,
            earned: he,
        },
        net: Purse {
            free: nf,
            earned: ne,
        },
        fee,
    })
}

fn credit(purse: &mut Purse, more: Purse) {
    purse.free += more.free;
    purse.earned += more.earned;
}

fn person(who: &str) -> Option<&str> {
    if who.is_empty() {
        return None;
    }
    lines::events::name(who, 100).ok()
}

fn number(s: &str, least: u64) -> Option<u64> {
    if !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse()
        .ok()
        .filter(|n| (least..=1_000_000_000).contains(n))
}

fn content(hex: &str) -> Option<String> {
    let bytes = hex
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|part| u8::from_str_radix(std::str::from_utf8(part).ok()?, 16).ok())
        .collect::<Option<Vec<_>>>()?;
    Some(String::from_utf8(bytes).unwrap_or_else(|_| hex.to_owned()))
}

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

impl State {
    pub fn find(&self, id: &str) -> Option<&Claim> {
        self.open.get(id).or_else(|| self.tracked.get(id)?.as_ref())
    }

    fn held(&self, who: &str, from: &str) -> Vec<Value> {
        let mut entries = self
            .open
            .range::<str, _>((std::ops::Bound::Included(from), std::ops::Bound::Unbounded))
            .filter(|(_, c)| c.payer == who || c.by == who);
        let mut visible = entries
            .by_ref()
            .take(50)
            .map(|(id, c)| json!(c.answer(id, None)))
            .collect::<Vec<_>>();
        if let Some((id, _)) = entries.next() {
            visible.push(json!({"more":format!("balance {who} {id}")}))
        }
        visible
    }

    fn offers(&self, from: &str) -> Value {
        let mut entries = self
            .open
            .iter()
            .filter(|(_, c)| c.phase == Phase::Offered)
            .map(|(id, c)| (format!("{:010} {id}", 9_999_999_999 - c.amount), id, c))
            .filter(|(place, _, _)| place.as_str() >= from)
            .collect::<Vec<_>>();
        entries.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        let mut result = entries
            .iter()
            .take(50)
            .map(|(_, id, c)| json!(c.answer(id, None)))
            .collect::<Vec<_>>();
        if let Some((place, _, _)) = entries.get(50) {
            result.push(json!({"more":format!("offers {place}")}))
        }
        Value::Array(result)
    }

    fn audit(&self) -> Value {
        let people = self
            .accounts
            .values()
            .map(|account| account.purse.sum())
            .sum::<u64>();
        let held = self
            .open
            .values()
            .map(|c| c.reward.sum() + c.bond.sum())
            .sum::<u64>();
        let total = people + held + self.fees + self.withdrawn;
        json!({"issued":self.issued,"adds_up":total==self.issued,"places":{"people":people,"held":held,"expired":0,"fees":self.fees,"withdrawn":self.withdrawn}})
    }

    pub fn answer(&self, q: &Ask<'_>) -> Value {
        let key = q.args.first().copied().unwrap_or_default();
        match q.op {
            0 => self.audit(),
            1 => {
                let purse = self.accounts.get(key).map(|a| a.purse).unwrap_or_default();
                let held = self.held(key, q.args.get(1).copied().unwrap_or_default());
                json!({"who":key,"has":purse.sum(),"today":self.day,"can_withdraw":(purse.free>0).then_some(purse.earned),"held":held})
            }
            3 => {
                let zero = Account::default();
                let account = self.accounts.get(key).unwrap_or(&zero);
                json!({"payer":key,"day":self.day,"paid_jobs":account.jobs,"gross_rewards":account.gross,"last_paid_day":account.last})
            }
            4 => self.offers(&q.args.join(" ")),
            5 => {
                if let Some(Some(parts)) = self.text.get(key) {
                    return json!(parts);
                }
                Ledger::default()
                    .content(key)
                    .map(Value::from)
                    .unwrap_or_else(|e| lines::fault(&e))
            }
            6 => {
                let mut counts = self.phases.clone();
                for c in self.open.values() {
                    *counts.entry(c.phase_name()).or_default() += 1
                }
                json!({"day":self.day,"counts":counts})
            }
            _ => unreachable!(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sparse_history() {
        let spec: Value = serde_json::from_slice(crate::SPEC).unwrap();
        let code: Vec<u8> = serde_json::from_value(spec["code"].clone()).unwrap();
        let plan = wtn_zyme::compile(&code).unwrap();
        let mut kernel = plan.kernel().unwrap();
        let queries = [Ask {
            op: 2,
            args: vec!["a.0000", "a.4095", "missing"],
        }];
        let mut state = State::start(&queries);
        for row in ["deposit p 1000000", "deposit m 1000000", "grant p 5000"] {
            state.event(&mut kernel, row).unwrap();
        }
        for k in (0..4096).map(|i| i * 293 % 4096) {
            let key = format!("a.{k:04}");
            for row in [
                format!("offer {key} p 21"),
                format!("claim {key} m"),
                format!("accept {key} p"),
            ] {
                state.event(&mut kernel, &row).unwrap();
            }
        }
        assert!(state.open.is_empty() && state.due.values().all(BTreeSet::is_empty));
        assert_eq!(state.accounts.len(), 2);
        assert_eq!(state.text.len(), 0);
        assert_eq!(state.tracked.len(), 3);
        assert_eq!(state.tracked.values().flatten().count(), 2);
        assert_eq!(state.ids.ranges, 1);
        assert_eq!(state.phases["paid"], 4096);
        assert_eq!(state.accounts["p"].gross, 21 * 4096);
        assert_eq!(state.fees, 4096 * 2);
        assert_eq!(state.audit()["adds_up"], true);
    }
}
