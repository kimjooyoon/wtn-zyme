use crate::{
    R, Value, json,
    settle::{bit, id, known, list, num, tuple},
    tranche::Step,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
mod margins;

#[rustfmt::skip]
pub(crate) const STEPS: &[Step] = &[
    Step { id:980, key:"coverage_quote.quote_refresh_plan", name:"cover_refresh", fields:&["pins:[id,rev,inputs]*","changes:[id,rev?]*"], tags:"cover_refresh pinned quote source dependency revision", out:"invalid:ids fetch:[id,rev]* deferred:ids", after:None },
    Step { id:981, key:"coverage_quote.review_cost_projection", name:"cover_review", fields:&["candidates:ids","facts:[id,class012,earned]*","review_unit","[reuse,make,unit]"], tags:"cover_review unique meter duplicate missing paid", out:"queries missing review_cost margins:[reuse,make,gain,pending]", after:Some(980) },
    Step { id:982, key:"coverage_quote.contingent_reward_bucket", name:"cover_bucket", fields:&["orders:[id,state?,earned]*"], tags:"cover_bucket evidence firm contingent held pending covered new excluded", out:"covered new held excluded pending net pending_credit", after:Some(981) },
    Step { id:983, key:"coverage_quote.source_review_filter", name:"cover_sources", fields:&["[maker?,rev]","host_read_ids","sources:[id,rev,maker?,proof?,paid01]*"], tags:"cover_sources authorized paid maker distinct predicates", out:"[rev,[proof,source]*]", after:Some(980) },
    Step { id:984, key:"coverage_quote.proof_route_partition", name:"cover_routes", fields:&["revision","orders:[id,proof?]*","sources:[rev,[proof,id]*]","reports:[rev,[source,proof,hit?]*,[proof,draft?]*]"], tags:"cover_routes proof partition exact byte recheck pending", out:"[id,reuse|reprove|make|hold,source?]*", after:Some(983) },
    Step { id:985, key:"coverage_quote.reuse_break_even_set", name:"cover_even", fields:&["covered:[id,net]*","reuse_cost","unit"], tags:"cover_even smallest profitable reuse prefix", out:"ids margin or hold", after:Some(984) },
    Step { id:986, key:"coverage_quote.production_cost_ceiling", name:"cover_ceiling", fields:&["new:[id,net,unit]*","[reuse_margin,sunk]"], tags:"cover_ceiling strict incremental production cost ceiling", out:"reuse before_spend gain max_new?", after:Some(984) },
    Step { id:987, key:"coverage_quote.payer_loss_budget", name:"cover_loss", fields:&["priced:[id,payer?,earned,avoidable]*","margin_floor"], tags:"cover_loss payer concentration avoidable cost loss", out:"dominant exposure worst ceiling gap or hold", after:Some(982) },
    Step { id:988, key:"coverage_quote.assignment_only_fallback", name:"cover_assigned", fields:&["orders:[id,assigned01,net,unit]*","fixed","minimum"], tags:"cover_assigned assigned subset fallback no open orders", out:"[assigned|pause,ids,margin]", after:Some(986) },
    Step { id:989, key:"coverage_quote.production_route_choice", name:"cover_choice", fields:&["reuse:[assigned,open_delta]","make:[assigned,open_delta]","win_pct","minimum"], tags:"cover_choice production route signed floor win rate", out:"[reuse|make|wait,reuse_margin,make_margin,gain]", after:Some(988) },
];

fn refresh(pins: &Value, changed: &Value) -> Option<Value> {
    let mut revisions = BTreeMap::new();
    let mut children = BTreeMap::<u64, Vec<u64>>::new();
    let mut degrees = BTreeMap::new();
    let mut ready = VecDeque::new();
    for row in list(pins, 1, 256)? {
        let [key, rev, parents] = tuple(row)?;
        let key = id(key)?;
        if revisions.insert(key, id(rev)?).is_some() {
            return None;
        }
        let mut seen = BTreeSet::new();
        for v in list(parents, 0, 256)? {
            let p = id(v)?;
            if !seen.insert(p) {
                return None;
            }
            children.entry(p).or_default().push(key);
        }
        degrees.insert(key, seen.len());
        if seen.is_empty() {
            ready.push_back(key);
        }
    }
    let mut observed = BTreeSet::new();
    let mut invalid = BTreeSet::new();
    let (mut fetch, mut deferred) = (vec![], vec![]);
    for row in list(changed, 0, 256)? {
        let [key, rev] = tuple(row)?;
        let key = id(key)?;
        if !observed.insert(key) {
            return None;
        }
        let before = *revisions.get(&key)?;
        let after = known(rev)?;
        if after != Some(before) {
            invalid.insert(key);
            if let Some(rev) = after {
                fetch.push([key, rev]);
            } else {
                deferred.push(key);
            }
        }
    }
    let mut visited = 0;
    while let Some(key) = ready.pop_front() {
        visited += 1;
        for &child in children.get(&key).into_iter().flatten() {
            if invalid.contains(&key) {
                invalid.insert(child);
            }
            let remaining = degrees.get_mut(&child)?;
            *remaining = remaining.checked_sub(1)?;
            if *remaining == 0 {
                ready.push_back(child);
            }
        }
    }
    (visited == revisions.len())
        .then(|| json!({"invalid":invalid,"fetch":fetch,"deferred":deferred}))
}

fn bucket(rows: &Value) -> Option<Value> {
    let mut seen = BTreeSet::new();
    let mut out =
        json!({"covered":[],"new":[],"pending":[],"held":[],"excluded":[],"pending_credit":0});
    let mut net = 0u64;
    for row in list(rows, 1, 256)? {
        let [key, state, earned] = tuple(row)?;
        let key = id(key)?;
        if !seen.insert(key) {
            return None;
        }
        let n = num(earned)?;
        let state = if state.is_null() {
            "pending"
        } else {
            state.as_str()?
        };
        match state {
            "covered" | "new" => net = net.checked_add(n)?,
            "held" | "pending" | "excluded" => (),
            _ => return None,
        }
        out[state].as_array_mut()?.push(json!(key));
    }
    out["net"] = json!(net);
    Some(out)
}

fn sources(host: &Value, access: &Value, rows: &Value) -> Option<Value> {
    let [maker, rev] = tuple(host)?;
    let (maker, rev) = (known(maker)?, id(rev)?);
    let mut allowed = BTreeSet::new();
    for v in list(access, 0, 256)? {
        if !allowed.insert(id(v)?) {
            return None;
        }
    }
    let mut selected = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for row in list(rows, 1, 256)? {
        let [key, at, owner, proof, paid] = tuple(row)?;
        let (key, at, owner, proof, paid) =
            (id(key)?, id(at)?, known(owner)?, known(proof)?, bit(paid)?);
        if !seen.insert(key) {
            return None;
        }
        if rev == at
            && maker.is_some()
            && maker == owner
            && paid
            && allowed.contains(&key)
            && let Some(proof) = proof
        {
            selected.entry(proof).or_insert(key);
        }
    }
    Some(json!([rev, selected.into_iter().collect::<Vec<_>>()]))
}

fn verdict(v: &Value) -> Option<bool> {
    if v.is_null() {
        Some(false)
    } else {
        v.as_bool()
    }
}
fn routes(rev: &Value, orders: &Value, sources: &Value, reports: &Value) -> Option<Value> {
    let [pin, pairs] = tuple(sources)?;
    let [checked, tests, hits] = tuple(reports)?;
    if id(pin)? != id(rev)? || id(checked)? != id(rev)? {
        return None;
    }
    let (mut exact, mut approved) = (BTreeMap::new(), BTreeSet::new());
    for row in list(pairs, 0, 256)? {
        let [proof, source] = tuple(row)?;
        let source = id(source)?;
        if !approved.insert(source) || exact.insert(id(proof)?, source).is_some() {
            return None;
        }
    }
    let mut rechecked = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for row in list(tests, 0, 256)? {
        let [source, proof, hit] = tuple(row)?;
        let (source, proof) = (id(source)?, id(proof)?);
        if !approved.contains(&source) || !seen.insert((source, proof)) {
            return None;
        }
        if verdict(hit)? {
            rechecked.entry(proof).or_insert(source);
        }
    }
    let mut draft = BTreeMap::new();
    for row in list(hits, 0, 256)? {
        let [proof, hit] = tuple(row)?;
        if draft.insert(id(proof)?, verdict(hit)?).is_some() {
            return None;
        }
    }
    let mut ids = BTreeSet::new();
    let mut result = vec![];
    for row in list(orders, 1, 256)? {
        let [key, proof] = tuple(row)?;
        let key = id(key)?;
        if !ids.insert(key) {
            return None;
        }
        let p = known(proof)?.unwrap_or(0);
        result.push(if let Some(src) = exact.get(&p) {
            json!([key, "reuse", src])
        } else if let Some(src) = rechecked.get(&p) {
            json!([key, "reprove", src])
        } else if draft.get(&p) == Some(&true) {
            json!([key, "make", null])
        } else {
            json!([key, "hold", null])
        });
    }
    Some(json!(result))
}

fn preview(name: &str, args: &[&Value]) -> Option<Value> {
    match (name, args) {
        ("cover_refresh", [a, b]) => refresh(a, b),
        ("cover_review", [a, b, c, d]) => margins::review(a, b, c, d),
        ("cover_bucket", [a]) => bucket(a),
        ("cover_sources", [a, b, c]) => sources(a, b, c),
        ("cover_routes", [a, b, c, d]) => routes(a, b, c, d),
        ("cover_even", [a, b, c]) => margins::break_even(a, b, c),
        ("cover_ceiling", [a, b]) => margins::ceiling(a, b),
        ("cover_loss", [a, b]) => margins::loss(a, b),
        ("cover_assigned", [a, b, c]) => margins::assigned(a, b, c),
        ("cover_choice", [a, b, c, d]) => margins::choice(a, b, c, d),
        _ => None,
    }
}

pub(crate) fn run(name: &str, params: &[&Value]) -> R<Value> {
    preview(name, params).ok_or((27, 0))
}
