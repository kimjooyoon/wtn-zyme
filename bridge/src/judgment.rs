use deals::{Ledger, Phase, Place};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn balance(ledger: &Ledger, who: &str) -> u64 {
    ledger.purse(&Place::Person(who.into())).sum()
}

pub struct Decision {
    claim: String,
    by: String,
    people: BTreeMap<String, u64>,
}

pub fn capture(before: &Ledger, line: &str) -> Option<Decision> {
    let mut fields = line.split_whitespace();
    let ("refute" | "clear", id, judge) = (fields.next()?, fields.next()?, fields.next()?) else {
        return None;
    };
    if fields.next().is_some() {
        return None;
    }
    let c = before.find(id)?;
    let people = [judge, &c.payer, &c.by, &c.disputed_by]
        .into_iter()
        .map(|name| (name.to_owned(), balance(before, name)))
        .collect();
    Some(Decision {
        claim: id.to_owned(),
        by: c.by.to_string(),
        people,
    })
}

pub fn receipt(doc: &Ledger, added: usize, decision: Option<Decision>) -> Value {
    let Some(Decision { claim, by, people }) = decision else {
        return json!({"added":added});
    };
    let next = match doc.find(&claim).map(|c| c.phase) {
        Some(Phase::Disputed) => "another_judge",
        Some(Phase::Refuted) => "not_paid",
        _ => "paid_later",
    };
    let mut gets = BTreeMap::new();
    for (who, was) in people {
        let gain = balance(doc, &who).saturating_sub(was);
        if gain > 0 {
            gets.insert(who, gain);
        }
    }
    json!({"added":added,"by":by,"claim":next,"gets":gets})
}
