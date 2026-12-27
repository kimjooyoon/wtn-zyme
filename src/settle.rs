use crate::{R, Value, book::fee, json, tranche::Step};
use std::collections::{BTreeMap, BTreeSet};
mod pricing;

#[rustfmt::skip]
pub(crate) const STEPS: &[Step] = &[
    Step { id:1000, key:"settlement_quote.reward_split_repair_plan", name:"split_check", fields:&["offers:[id,gross,free,earned]*"], tags:"split_check reward split repair gross", out:"balanced:[id,free,earned]* requote:ids", after:None },
    Step { id:1001, key:"settlement_quote.order_fee_schedule", name:"fee_schedule", fields:&["rewards:[id,free,earned]*"], tags:"fee_schedule settlement order rounding charge", out:"[charges:[id,fee]*,total]", after:Some(1000) },
    Step { id:1002, key:"settlement_quote.fee_source_waterfall", name:"fee_waterfall", fields:&["rewards:[id,free,earned]*","charges:[id,fee]*"], tags:"fee_waterfall net free first settlement", out:"rows:[id,free,earned]* totals:[counted,free,earned,fee]", after:Some(1001) },
    Step { id:1003, key:"settlement_quote.earned_floor_projection", name:"earned_floor", fields:&["rewards:[id,free,earned]*","expiry:bit*"], tags:"earned_floor guaranteed net reward expiry", out:"[counted,free,earned,fee]", after:Some(1000) },
    Step { id:1004, key:"settlement_quote.payer_debit_breakdown", name:"debit_orders", fields:&["orders:[id,payer?,seller?,cost,owned01]*","steps:order_ids*"], tags:"debit_orders distinct dependencies payer debit", out:"debits:[payer,cost]* held:ids", after:None },
    Step { id:1005, key:"settlement_quote.stake_reserve_guard", name:"debit_guard", fields:&["debits:[payer,cost]*","funds:[payer,balance,stake,reserve]*"], tags:"debit_guard locked stake reserve shortfall funding", out:"[payer,remainder,gap]*", after:Some(1004) },
    Step { id:1006, key:"settlement_quote.seller_scope_repricing", name:"seller_reprice", fields:&["orders:[id,payer?,seller?,cost,owned01]*","approved_seller_ids"], tags:"seller_reprice seller scope owned dependency", out:"priced:[id,cost]* reuse:ids held:ids", after:Some(1004) },
    Step { id:1007, key:"settlement_quote.settlement_spend_limit", name:"settle_limit", fields:&["rewards:[id,free,earned]*","costs:uint*","minimum"], tags:"settle_limit minimum return safe earned spend", out:"[incremental_budget,deficit]", after:Some(1003) },
    Step { id:1008, key:"settlement_quote.review_change_detector", name:"review_changes", fields:&["review:[pin,terms,funds]","fresh:[pin,terms,funds]"], tags:"review_changes funding terms allowance order split pin", out:"same|requote reason", after:Some(1005) },
    Step { id:1009, key:"settlement_quote.quote_input_packing", name:"pack_quote", fields:&["terms:[id,payer?,seller?,proof?,free,earned,cost]*"], tags:"pack_quote lossless terms shared dictionary 65536 bytes", out:"[keys,rows] or hold", after:Some(1008) },
];

pub(crate) fn tuple<const N: usize>(v: &Value) -> Option<&[Value; N]> {
    v.as_array()?.as_slice().try_into().ok()
}
pub(crate) fn list(v: &Value, min: usize, max: usize) -> Option<&[Value]> {
    let rows = v.as_array()?;
    (min..=max).contains(&rows.len()).then_some(rows)
}
pub(crate) fn num(v: &Value) -> Option<u64> {
    v.as_u64().filter(|n| *n <= 1_000_000_000)
}
pub(crate) fn id(v: &Value) -> Option<u64> {
    num(v).filter(|n| *n > 0)
}
pub(crate) fn known(v: &Value) -> Option<Option<u64>> {
    if v.is_null() {
        Some(None)
    } else {
        Some(Some(id(v)?))
    }
}
pub(crate) fn bit(v: &Value) -> Option<bool> {
    match v.as_u64()? {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}
pub(crate) fn token(v: &Value, max: usize) -> Option<&str> {
    v.as_str().filter(|s| {
        (1..=max).contains(&s.len())
            && !s.contains(['#', '"'])
            && !s.chars().any(|c| c.is_control() || c.is_whitespace())
    })
}
pub(crate) fn counted(earned: u64) -> Option<u64> {
    earned.checked_sub(fee(earned))
}
pub(crate) fn packed(value: Value) -> Option<Value> {
    let bytes = serde_json::to_vec(&value).ok()?.len();
    Some(if bytes > 65536 {
        json!({"hold":"size","bytes":bytes})
    } else {
        value
    })
}

fn repair(input: &Value) -> Option<Value> {
    let mut seen = BTreeSet::new();
    let (mut balanced, mut requote) = (Vec::new(), Vec::new());
    for row in list(input, 1, 256)? {
        let [order, gross, f, e] = tuple(row)?;
        let (order, gross, f, e) = (id(order)?, num(gross)?, num(f)?, num(e)?);
        if !seen.insert(order) {
            return None;
        }
        if gross > 0 && f.checked_add(e)? == gross {
            balanced.push([order, f, e]);
        } else {
            requote.push(order);
        }
    }
    Some(json!({"balanced":balanced,"requote":requote}))
}

fn rewards(input: &Value) -> Option<Vec<[u64; 3]>> {
    let mut seen = BTreeSet::new();
    list(input, 1, 256)?
        .iter()
        .map(|r| {
            let [order, f, e] = tuple(r)?;
            let (order, f, e) = (id(order)?, num(f)?, num(e)?);
            (seen.insert(order) && (1..=1_000_000_000).contains(&f.checked_add(e)?))
                .then_some([order, f, e])
        })
        .collect()
}

fn schedule(input: &Value) -> Option<Value> {
    let mut total = 0u64;
    let mut costs = Vec::new();
    for [key, f, e] in rewards(input)? {
        let charge = fee(f.checked_add(e)?);
        costs.push([key, charge]);
        total = total.checked_add(charge)?;
    }
    Some(json!([costs, total]))
}

fn project(input: &Value, terms: &Value, expiry: bool) -> Option<Value> {
    let items = rewards(input)?;
    let terms = list(terms, items.len(), items.len())?;
    let mut totals = [0u64; 4];
    let mut rows = Vec::new();
    for ([order, mut f, e], term) in items.into_iter().zip(terms) {
        if expiry && bit(term)? {
            f = 0;
        }
        let charge = fee(f.checked_add(e)?);
        if !expiry && *term != json!([order, charge]) {
            return None;
        }
        let free = f.saturating_sub(charge);
        let earned = e.checked_sub(charge.saturating_sub(f))?;
        rows.push([order, free, earned]);
        for (sum, value) in totals.iter_mut().zip([counted(e)?, free, earned, charge]) {
            *sum = sum.checked_add(value)?;
        }
    }
    Some(if expiry {
        json!(totals)
    } else {
        json!({"rows":rows,"totals":totals})
    })
}

fn limit(input: &Value, costs: &Value, min: &Value) -> Option<Value> {
    let guaranteed = rewards(input)?
        .iter()
        .try_fold(0u64, |n, row| n.checked_add(counted(row[2])?))?;
    let required = list(costs, 0, 256)?
        .iter()
        .try_fold(num(min)?, |n, v| n.checked_add(num(v)?))?;
    Some(json!([
        guaranteed.saturating_sub(required),
        required.saturating_sub(guaranteed)
    ]))
}

fn preview(name: &str, args: &[&Value]) -> Option<Value> {
    match (name, args) {
        ("split_check", [rows]) => repair(rows),
        ("fee_schedule", [rows]) => schedule(rows),
        ("fee_waterfall", [rows, fees]) => project(rows, fees, false),
        ("earned_floor", [rows, mask]) => project(rows, mask, true),
        ("debit_orders", [orders, steps]) => pricing::debits(orders, steps),
        ("debit_guard", [debits, funds]) => pricing::guard(debits, funds),
        ("seller_reprice", [orders, sellers]) => pricing::sellers(orders, sellers),
        ("settle_limit", [rows, costs, min]) => limit(rows, costs, min),
        ("review_changes", [old, new]) => pricing::review(old, new),
        ("pack_quote", [terms]) => pricing::pack(terms),
        _ => None,
    }
}

pub(crate) fn run(name: &str, params: &[&Value]) -> R<Value> {
    preview(name, params).ok_or((27, 0))
}
