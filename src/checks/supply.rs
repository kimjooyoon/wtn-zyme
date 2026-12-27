use super::{R, Value, hash, json, list, n, pin};
use crate::library::Bank;
use std::collections::BTreeSet;
use std::sync::OnceLock;

pub(crate) mod claims;
mod external;
pub(crate) mod quotes;
mod selected;
mod slots;

pub(crate) fn job() -> Value {
    let mut ops = (0..8).map(|i| json!([10, i])).collect::<Vec<_>>();
    let mut node = |op, x, y| {
        let at = ops.len();
        ops.push(json!([op, x, y]));
        at
    };
    let enough = node(35, 0, 1);
    let left = node(43, 0, 1);
    let cost = node(35, left, 4);
    let balance = node(35, 2, 3);
    let cash = node(43, 2, 3);
    let available = node(35, cash, 4);
    let after = node(43, cash, 4);
    let reserve = node(35, after, 5);
    let price = node(35, 6, 4);
    let stake = node(35, 7, 5);
    let pass = [cost, balance, available, reserve, price, stake]
        .into_iter()
        .fold(enough, |a, b| node(41, a, b));
    let one = ops.len();
    ops.push(json!([1, 1]));
    ops.push(json!([45, pass, one]));
    ops.push(json!([48, one + 1]));
    json!([1, 0, [], ops])
}

#[derive(Clone, Copy)]
struct Step {
    takes: u64,
    gives: u64,
}

fn close(mut known: u64, rules: &[Step], mut pending: u64) -> (u64, u64) {
    loop {
        let before = known;
        let mut scan = pending;
        while scan != 0 {
            let i = scan.trailing_zeros();
            let step = rules[i as usize];
            scan &= scan - 1;
            if step.takes & !known == 0 {
                pending &= !(1u64 << i);
                known |= step.gives;
            }
        }
        if known == before || pending == 0 {
            return (known, pending);
        }
    }
}

fn mask(size: usize) -> u64 {
    u64::MAX.checked_shl(size as u32).unwrap_or(0) ^ u64::MAX
}
fn sum(x: u64, y: u64) -> R<u64> {
    x.checked_add(y).ok_or((4, 0))
}

fn numbers<const N: usize>(v: &Value) -> R<[u64; N]> {
    let values = list(v)?;
    if values.len() != N {
        return Err((27, N));
    }
    let mut result = [0; N];
    for (dst, src) in result.iter_mut().zip(values) {
        *dst = n(src)?;
    }
    Ok(result)
}

pub(crate) fn review(request: &[Value]) -> R<Value> {
    if let [mode, revisions, cap, signal] = request
        && *mode == 6
    {
        return external::review(revisions, cap, signal);
    }
    if let [mode, request, receipt, packet] = request
        && *mode == 5
    {
        return quotes::trace(request, receipt, packet);
    }
    if let [mode, pair, code] = request
        && *mode == 4
    {
        return quotes::series(pair, code);
    }
    if let [mode, args @ ..] = request
        && *mode == 2
    {
        return selected::project(args);
    }
    let [revision, terms, existing, options] = request else {
        return Err((27, 0));
    };
    let mut report = evaluate(revision, terms, existing, list(options)?, false)?;
    report[4] = json!([revision, hash(&json!([65, 1, request]))]);
    Ok(report)
}

fn evaluate(
    revision: &Value,
    terms: &Value,
    existing: &Value,
    choices: &[Value],
    draft: bool,
) -> R<Value> {
    let [
        have,
        want,
        cap,
        balance,
        reserve,
        max_cost,
        max_stake,
        sellers,
    ] = numbers(terms)?;
    let orders = list(existing)?;
    if !pin(revision, 64) || want == 0 || orders.len() > 64 || choices.len() > 16 {
        return Err((27, 1));
    }
    let mut ids = BTreeSet::new();
    let mut held = 0;
    let mut steps = Vec::with_capacity(64);
    for (i, row) in orders.iter().enumerate() {
        let [id, paid, cost, takes, gives] = numbers(row)?;
        if paid > 1 || cost == 0 || gives == 0 || !ids.insert(id) {
            return Err((27, i));
        }
        held = sum(held, cost)?;
        steps.push(Step {
            takes: if paid == 1 { 0 } else { takes },
            gives,
        });
    }
    let (supply, blocked) = close(have, &steps, mask(steps.len()));
    let missing = want & !supply;
    static PLAN: OnceLock<R<crate::Plan>> = OnceLock::new();
    let plan = PLAN
        .get_or_init(|| Ok(Bank::default().product(&job())?.plan))
        .as_ref()
        .map_err(|e| *e)?;
    let mut kernel = plan.kernel()?;
    let mut best = None;
    let mut seen = BTreeSet::new();
    let mut rows = Vec::with_capacity(choices.len());
    for (i, choice) in choices.iter().enumerate() {
        let [rev, quote, lines] = list(choice)? else {
            return Err((27, i));
        };
        let lines = list(lines)?;
        if !pin(rev, 64)
            || !(pin(quote, 64) || draft && quote.is_null() && choices.len() == 1)
            || !seen.insert(quote.as_str())
            || lines.is_empty()
            || lines.len() + orders.len() > 64
        {
            return Err((27, i));
        }
        steps.truncate(orders.len());
        let (mut cost, mut stake, mut makers) = (0, 0, 0u64);
        let mut offered = BTreeSet::new();
        for line in lines {
            let [id, who, price, bond, takes, gives] = numbers(line)?;
            if price == 0 || gives == 0 || who >= 64 || ids.contains(&id) || !offered.insert(id) {
                return Err((27, i));
            }
            cost = sum(cost, price)?;
            stake = sum(stake, bond)?;
            makers |= 1u64 << who;
            steps.push(Step { takes, gives });
        }
        let added = mask(steps.len()) ^ mask(orders.len());
        let (result, unmet) = close(supply, &steps, blocked | added);
        let [fits] = *kernel.apply(&[
            cap, held, balance, reserve, cost, stake, max_cost, max_stake,
        ])?
        else {
            return Err((31, 0));
        };
        let mut redundant = 0u64;
        if want & !result == 0 {
            for j in 0..lines.len() {
                let without = added ^ (1u64 << (orders.len() + j));
                if want & !close(supply, &steps, blocked | without).0 == 0 {
                    redundant |= 1u64 << j;
                }
            }
        }
        let faults = u64::from(rev != revision)
            | (u64::from(makers & !sellers != 0) << 1)
            | (u64::from(fits == 0) << 2)
            | (u64::from(want & !result != 0 || unmet & added != 0) << 3)
            | (u64::from(redundant != 0) << 4);
        if faults == 0 {
            let rank = (cost, stake, i);
            best = Some(best.map_or(rank, |prev| std::cmp::min(prev, rank)));
        }
        rows.push(json!([i, faults, cost, stake, redundant]));
    }
    let index = best.map(|(_, _, i)| i);
    let action = if missing == 0 {
        0
    } else if index.is_some() {
        1
    } else {
        2
    };
    Ok(json!([
        65,
        [action, index, false],
        [held, supply, blocked, missing],
        rows,
        null
    ]))
}
