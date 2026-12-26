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

include!("stream/state.rs");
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
