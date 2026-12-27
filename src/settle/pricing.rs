use super::*;

struct Order {
    payer: Option<u64>,
    seller: Option<u64>,
    cost: u64,
    owned: bool,
}
fn orders(input: &Value) -> Option<BTreeMap<u64, Order>> {
    let mut out = BTreeMap::new();
    for row in list(input, 1, 256)? {
        let [key, payer, seller, cost, owned] = tuple(row)?;
        let data = Order {
            payer: known(payer)?,
            seller: known(seller)?,
            cost: num(cost)?,
            owned: bit(owned)?,
        };
        if out.insert(id(key)?, data).is_some() {
            return None;
        }
    }
    Some(out)
}
type Debits = BTreeMap<u64, u64>;
fn add(debits: &mut Debits, payer: u64, cost: u64) -> Option<()> {
    let balance = debits.entry(payer).or_default();
    *balance = balance.checked_add(cost)?;
    Some(())
}
pub(super) fn debits(input: &Value, steps: &Value) -> Option<Value> {
    let orders = orders(input)?;
    let mut seen = BTreeSet::new();
    let mut costs = Debits::new();
    let mut held = Vec::new();
    for step in list(steps, 1, 256)? {
        for key in list(step, 1, 256)? {
            let key = id(key)?;
            if !seen.insert(key) {
                continue;
            }
            if seen.len() > 256 {
                return None;
            }
            match orders.get(&key) {
                Some(row) if row.owned => (),
                Some(Order {
                    payer: Some(p),
                    seller: Some(_),
                    cost,
                    ..
                }) => add(&mut costs, *p, *cost)?,
                _ => held.push(key),
            }
        }
    }
    Some(json!({"debits":costs.into_iter().collect::<Vec<_>>(),"held":held}))
}

fn balances(costs: &Debits, funds: &Value) -> Option<Vec<[u64; 3]>> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for row in list(funds, 1, 256)? {
        let [payer, amount, stake, reserve] = tuple(row)?;
        let p = id(payer)?;
        if !seen.insert(p) {
            return None;
        }
        let total = costs
            .get(&p)
            .copied()
            .unwrap_or(0)
            .checked_add(num(stake)?)?
            .checked_add(num(reserve)?)?;
        let amount = num(amount)?;
        out.push([
            p,
            amount.saturating_sub(total),
            total.saturating_sub(amount),
        ]);
    }
    costs.keys().all(|p| seen.contains(p)).then_some(out)
}
pub(super) fn guard(input: &Value, funds: &Value) -> Option<Value> {
    let mut costs = Debits::new();
    for row in list(input, 0, 256)? {
        let [payer, cost] = tuple(row)?;
        if costs.insert(id(payer)?, num(cost)?).is_some() {
            return None;
        }
    }
    Some(json!(balances(&costs, funds)?))
}
pub(super) fn sellers(input: &Value, sellers: &Value) -> Option<Value> {
    let mut approved = BTreeSet::new();
    for s in list(sellers, 0, 256)? {
        if !approved.insert(id(s)?) {
            return None;
        }
    }
    let (mut priced, mut reuse, mut held) = (vec![], vec![], vec![]);
    for (key, row) in orders(input)? {
        if row.owned {
            reuse.push(key);
        } else if row.payer.is_some() && row.seller.is_some_and(|s| approved.contains(&s)) {
            priced.push([key, row.cost]);
        } else {
            held.push(key);
        }
    }
    Some(json!({"priced":priced,"reuse":reuse,"held":held}))
}

struct Terms {
    costs: Debits,
    private: bool,
    packed: Value,
}
fn terms(input: &Value) -> Option<Terms> {
    let mut seen = BTreeSet::new();
    let mut refs = BTreeMap::new();
    let mut keys = vec![];
    let mut rows = vec![];
    let mut costs = Debits::new();
    let mut private = false;
    for row in list(input, 1, 256)? {
        let [order, payer, seller, proof, f, e, cost] = tuple(row)?;
        let order = id(order)?;
        let (f, e, cost) = (num(f)?, num(e)?, num(cost)?);
        if !seen.insert(order) || !(1..=1_000_000_000).contains(&f.checked_add(e)?) {
            return None;
        }
        let p = known(payer)?;
        if let Some(who) = p {
            add(&mut costs, who, cost)?;
        } else {
            private = true;
        }
        let mut key = |v: &Value| -> Option<usize> {
            if v.is_null() {
                private = true;
            } else if v.is_string() {
                token(v, 500)?;
            } else {
                id(v)?;
            }
            let repr = serde_json::to_string(v).ok()?;
            Some(*refs.entry(repr).or_insert_with(|| {
                keys.push(v.clone());
                keys.len() - 1
            }))
        };
        rows.push(json!([order, p, key(seller)?, key(proof)?, f, e, cost]));
    }
    Some(Terms {
        costs,
        private,
        packed: json!([keys, rows]),
    })
}
pub(super) fn pack(input: &Value) -> Option<Value> {
    packed(terms(input)?.packed)
}
fn check(v: &Value) -> Option<(&[Value; 3], bool, bool)> {
    let data = tuple(v)?;
    let [pin, items, funds] = data;
    id(pin)?;
    let parsed = terms(items)?;
    let funded = balances(&parsed.costs, funds)?.iter().all(|x| x[2] == 0);
    Some((data, parsed.private, funded))
}
pub(super) fn review(old: &Value, new: &Value) -> Option<Value> {
    let (prior, private, funded) = check(old)?;
    let (fresh, unknown, ready) = check(new)?;
    let reason = if private || unknown {
        "unknown"
    } else if prior[0] != fresh[0] {
        "revision"
    } else if prior[1] != fresh[1] {
        "terms"
    } else if prior[2] != fresh[2] {
        "funding"
    } else if !funded || !ready {
        "deficit"
    } else {
        return Some(json!(["same"]));
    };
    Some(json!(["requote", reason]))
}
