use super::*;

fn amount(v: &Value) -> Option<i64> {
    i64::try_from(num(v)?).ok()
}
fn signed(v: &Value) -> Option<i64> {
    v.as_i64().filter(|x| x.unsigned_abs() <= 1_000_000_000)
}
fn unique(v: &Value, seen: &mut BTreeSet<u64>) -> Option<u64> {
    let key = id(v)?;
    seen.insert(key).then_some(key)
}

pub(super) fn review(
    candidates: &Value,
    facts: &Value,
    meter: &Value,
    costs: &Value,
) -> Option<Value> {
    let [reuse, make, unit] = tuple(costs)?;
    let (reuse, make, unit) = (amount(reuse)?, amount(make)?, amount(unit)?);
    let mut table = BTreeMap::new();
    for v in list(facts, 0, 256)? {
        let [key, class, net] = tuple(v)?;
        let class = num(class)?;
        if class > 2 || table.insert(id(key)?, (class, amount(net)?)).is_some() {
            return None;
        }
    }
    let (mut queries, mut missing) = (vec![], vec![]);
    let (mut margin, mut gain) = (None, -make);
    let mut seen = BTreeSet::new();
    for key in list(candidates, 1, 256)? {
        let key = id(key)?;
        if !seen.insert(key) {
            continue;
        }
        queries.push(key);
        match table.get(&key).copied() {
            Some((1, n)) => {
                margin = Some(margin.unwrap_or(-reuse).checked_add(n.checked_sub(unit)?)?)
            }
            Some((2, n)) => gain = gain.checked_add(n.checked_sub(unit)?)?,
            Some(_) => (),
            None => missing.push(key),
        }
    }
    let reuse = margin.unwrap_or(0);
    let cost = num(meter)?.checked_mul(queries.len() as u64)?;
    Some(
        json!({"queries":queries,"missing":missing,"review_cost":cost,
        "margins":[reuse,reuse.checked_add(gain)?,gain,0]}),
    )
}

pub(super) fn break_even(rows: &Value, fixed: &Value, unit: &Value) -> Option<Value> {
    let (mut margin, unit) = (-amount(fixed)?, amount(unit)?);
    let mut seen = BTreeSet::new();
    let mut ranked = Vec::new();
    for row in list(rows, 1, 256)? {
        let [key, earned] = tuple(row)?;
        ranked.push((std::cmp::Reverse(amount(earned)?), unique(key, &mut seen)?));
    }
    ranked.sort_unstable();
    let mut ids = Vec::new();
    for (std::cmp::Reverse(net), key) in ranked {
        ids.push(key);
        margin = margin.checked_add(net.checked_sub(unit)?)?;
        if margin > 0 {
            return Some(json!({"ids":ids,"margin":margin}));
        }
    }
    Some(json!({"hold":"unprofitable"}))
}

pub(super) fn ceiling(rows: &Value, baseline: &Value) -> Option<Value> {
    let [reuse, sunk] = tuple(baseline)?;
    let reuse = signed(reuse)?;
    num(sunk)?;
    let mut seen = BTreeSet::new();
    let mut gain = 0i64;
    for row in list(rows, 1, 256)? {
        let [key, earned, unit] = tuple(row)?;
        unique(key, &mut seen)?;
        gain = gain.checked_add(amount(earned)?.checked_sub(amount(unit)?)?)?;
    }
    let max = (gain > 0).then(|| gain - 1);
    Some(json!({"reuse":reuse,"before_spend":reuse.checked_add(gain)?,"gain":gain,"max_new":max}))
}

pub(super) fn loss(rows: &Value, floor: &Value) -> Option<Value> {
    let floor = amount(floor)?;
    let mut seen = BTreeSet::new();
    let mut total = 0i64;
    let mut groups = BTreeMap::<Option<u64>, (i64, i64)>::new();
    for row in list(rows, 1, 256)? {
        let [key, payer, n, cost] = tuple(row)?;
        unique(key, &mut seen)?;
        let gross = amount(n)?;
        let net = gross.checked_sub(amount(cost)?)?;
        let group = groups.entry(known(payer)?).or_default();
        group.0 = group.0.checked_add(gross)?;
        group.1 = group.1.checked_add(net)?;
        total = total.checked_add(net)?;
    }
    if groups.contains_key(&None) {
        return Some(json!({"hold":"unknown_payer"}));
    }
    let exposure = groups.values().map(|r| r.0).max()?;
    let dominant: Vec<_> = groups
        .iter()
        .filter_map(|(&p, &(n, _))| (n == exposure).then_some(p))
        .collect();
    let worst = total.checked_sub(groups.values().map(|r| r.1).max()?.max(0))?;
    let room = worst.checked_sub(floor)?;
    Some(
        json!({"dominant":dominant,"exposure":exposure,"worst":worst,
        "ceiling":room.max(0),"gap":room.checked_neg()?.max(0)}),
    )
}

pub(super) fn assigned(rows: &Value, fixed: &Value, min: &Value) -> Option<Value> {
    let mut margin = -amount(fixed)?;
    let minimum = amount(min)?;
    let mut ids = Vec::new();
    let mut seen = BTreeSet::new();
    for row in list(rows, 1, 256)? {
        let [key, is_assigned, n, cost] = tuple(row)?;
        let key = unique(key, &mut seen)?;
        let gain = amount(n)?.checked_sub(amount(cost)?)?;
        if bit(is_assigned)? && gain > 0 {
            ids.push(key);
            margin = margin.checked_add(gain)?;
        }
    }
    Some(if margin > 0 && margin >= minimum {
        json!(["assigned", ids, margin])
    } else {
        json!(["pause", [], margin])
    })
}

pub(super) fn choice(reuse: &Value, make: &Value, win: &Value, min: &Value) -> Option<Value> {
    let pct = amount(win).filter(|x| *x <= 100)?;
    let minimum = amount(min)?;
    let score = |row: &Value| {
        let [assigned, open] = tuple(row)?;
        signed(assigned)?.checked_add(signed(open)?.checked_mul(pct)?.div_euclid(100))
    };
    let (reuse, make) = (score(reuse)?, score(make)?);
    let best = make.max(reuse);
    let route = if best <= 0 || best < minimum {
        "wait"
    } else if make > reuse {
        "make"
    } else {
        "reuse"
    };
    Some(json!([route, reuse, make, make.checked_sub(reuse)?]))
}
