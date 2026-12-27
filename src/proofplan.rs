use crate::{R, Value, gatereview::input::*, json, tranche::Step};
use std::collections::BTreeMap;

mod terms;

const DAG: &str = "[id,parents]*";
const TERMS: &str = "[id,bool|amount|axiom|add|sub|eq|and|not|claim,arg_or_null,parents]*";
const ALLOW: &str = "axioms:[lemma,origin_sha256,bool|amount,value]*";
const PEAK: u64 = 134_217_728;
#[rustfmt::skip]
pub(crate) const STEPS: &[Step] = &[
    Step{id:1160,key:"effect_proof.effect_obligation_builder",name:"ep_goals",fields:&["op:0_read|1_debit|2_replay","revision|balance|last|scope|receipt*"],tags:"ep_goals obligations scope revision frame balance replay",out:"[required_mask,goals,field_rules]",after:None},
    Step{id:1161,key:"effect_proof.axiom_origin_manifest",name:"ep_axioms",fields:&[TERMS,"root",ALLOW],tags:"ep_axioms manifest reachable transitive assumption lemma origins",out:"[referenced_origins,unlisted_terms]|bad_edge",after:None},
    Step{id:1162,key:"effect_proof.proof_graph_order",name:"ep_order",fields:&[DAG,"root"],tags:"ep_order proof graph order premises missing cycle",out:"[order,ids]|[cause,from,to]",after:Some(1161)},
    Step{id:1163,key:"effect_proof.typed_inference_replay",name:"ep_infer",fields:&[TERMS,"root",ALLOW],tags:"ep_infer typed inference replay guard balance conclusion sort",out:"[derived|conditional|counterexample,sort,value]|blocked",after:Some(1162)},
    Step{id:1164,key:"effect_proof.capability_proof_selection",name:"ep_witness",fields:&["[actor,subject,op0..2,now]","[id,actor,subject,mask1..7,until,live|revoked|unknown]*"],tags:"ep_witness host scoped least privilege grant revoked authority",out:"[candidate,id]|[blocked,null]",after:Some(1160)},
    Step{id:1165,key:"effect_proof.frame_lemma_synthesis",name:"ep_frame",fields:&["fields:ids","writes:ids","[field,before,after]*"],tags:"ep_frame frame lemma unchanged region missing equality",out:"[closed_ranges,open_fields]",after:Some(1160)},
    Step{id:1166,key:"effect_proof.balance_proof_decomposition",name:"ep_balance",fields:&["limit","debits","credits","fees"],tags:"ep_balance conservation debit credit fee range overflow",out:"[balanced|range|mismatch,[debit,credit,fee,total],room]",after:Some(1160)},
    Step{id:1167,key:"effect_proof.missing_branch_queue",name:"ep_queue",fields:&["[goal,parents,ordered_terms_sha256]*",TERMS,"[goal,claim_root]*"],tags:"ep_queue branch roots missing dependency queue rejected success",out:"unproved_goal_ids",after:Some(1163)},
    Step{id:1168,key:"effect_proof.premise_lifetime_plan",name:"ep_lifetime",fields:&["[id,bytes,parents]*"],tags:"ep_lifetime last use release checker peak 134217728 bytes",out:"[plan,peak,releases]|[blocked,node,needed]",after:Some(1162)},
    Step{id:1169,key:"effect_proof.proof_failure_slice",name:"ep_failure",fields:&[TERMS,"root",ALLOW],tags:"ep_failure independent failure reproducer minimal trace bad rule",out:"[reason,id,terms]|[none,null,[]]",after:Some(1163)},
];

fn operation(v: &Value) -> Option<usize> {
    nat(v).filter(|&op| op <= 2).map(|n| n as usize)
}

fn goals(v: &Value, fields: &Value) -> Option<Value> {
    let op = operation(v)?;
    let mut rules = BTreeMap::new();
    for field in list(fields, 5)? {
        let field = field.as_str()?;
        let rule = match (op, field) {
            (1, "revision") => "increment",
            (1, "balance") => "debit",
            (1, "last" | "receipt") => "record",
            (_, "revision" | "balance" | "last" | "receipt" | "scope") => "equal",
            _ => return None,
        };
        if rules.insert(field, rule).is_some() {
            return None;
        }
    }
    if rules.is_empty() {
        return None;
    }
    let required = ["scope", "revision", "frame", "balance", "replay"];
    let mask = [7, 15, 31][op];
    Some(json!([
        mask,
        &required[..op + 3],
        rules.into_iter().collect::<Vec<_>>()
    ]))
}

fn witness(goal: &Value, grants: &Value) -> Option<Value> {
    let [actor, key, op, now] = row(goal)?;
    let (actor, key, op, now) = (id(actor)?, id(key)?, operation(op)?, nat(now)?);
    let mut choice = None;
    let mut seen = Ids::new();
    for grant in list(grants, LIMIT)? {
        let [k, who, subject, mask, until, status] = row(grant)?;
        let (k, who, subject) = (id(k)?, id(who)?, id(subject)?);
        let (mask, until, status) = (id(mask).filter(|&n| n <= 7)?, nat(until)?, status.as_str()?);
        if !seen.insert(k) || !matches!(status, "live" | "revoked" | "unknown") {
            return None;
        }
        if (who, subject, mask) == (actor, key, 1 << op)
            && until > now
            && status == "live"
            && choice.is_none_or(|old| (until, k) < old)
        {
            choice = Some((until, k));
        }
    }
    Some(match choice {
        Some((_, k)) => json!(["candidate", k]),
        None => json!(["blocked", null]),
    })
}

fn frame(all: &Value, writes: &Value, facts: &Value) -> Option<Value> {
    let (all, writes) = (ids(all)?, ids(writes)?);
    if all.is_empty() || !writes.is_subset(&all) {
        return None;
    }
    let mut known = BTreeMap::new();
    for fact in list(facts, LIMIT)? {
        let [k, a, b] = row(fact)?;
        let k = id(k)?;
        if !all.contains(&k) || known.insert(k, nat(a)? == nat(b)?).is_some() {
            return None;
        }
    }
    let mut ranges: Vec<(Id, Id)> = vec![];
    let mut open = Vec::new();
    for &k in all.difference(&writes) {
        match known.get(&k) {
            None => open.push((k, "missing")),
            Some(false) => open.push((k, "changed")),
            Some(true) => match ranges.last_mut() {
                Some((_, end)) if *end + 1 == k => *end = k,
                _ => ranges.push((k, k)),
            },
        }
    }
    Some(json!([ranges, open]))
}

fn sum(v: &Value, empty: bool) -> Option<u64> {
    let entries = list(v, LIMIT)?;
    if !empty && entries.is_empty() {
        return None;
    }
    entries
        .iter()
        .try_fold(0u64, |acc, n| acc.checked_add(nat(n)?))
}

fn balance(max: &Value, debits: &Value, credits: &Value, fees: &Value) -> Option<Value> {
    let (limit, d, c, f) = (
        id(max)?,
        sum(debits, false)?,
        sum(credits, false)?,
        sum(fees, true)?,
    );
    let total = c.checked_add(f)?;
    let state = if d.max(total) > limit {
        "range"
    } else if d != total {
        "mismatch"
    } else {
        "balanced"
    };
    Some(json!([
        state,
        [d, c, f, total],
        limit.checked_sub(total.max(d))
    ]))
}

fn lifetime(nodes: &Value) -> Option<Value> {
    let mut dag = Dag::default();
    let mut uses = BTreeMap::new();
    let mut order = vec![];
    for entry in list(nodes, LIMIT)? {
        let [key, size, parents] = row(entry)?;
        let (key, size) = (id(key)?, id(size)?);
        dag.add(key, parents)?;
        for dep in &dag.deps[&key] {
            *uses.get_mut(dep)? += 1usize;
        }
        uses.insert(key, 0usize);
        order.push((key, size));
    }
    let root = order.last()?.0;
    let mut live = BTreeMap::new();
    let (mut used, mut peak) = (0, 0);
    let mut plan = Vec::new();
    for (key, size) in order {
        used += size;
        peak = peak.max(used);
        if peak > PEAK {
            return Some(json!(["blocked", key, peak]));
        }
        live.insert(key, size);
        let mut removed = vec![];
        for p in &dag.deps[&key] {
            let n = uses.get_mut(p)?;
            *n -= 1;
            if *n == 0 {
                removed.push(*p)
            }
        }
        if uses[&key] == 0 && key != root {
            removed.push(key)
        }
        for k in &removed {
            used -= live.remove(k)?;
        }
        plan.push((key, removed));
    }
    Some(json!(["plan", peak, plan]))
}

fn decide(name: &str, params: &[&Value]) -> Option<Value> {
    match (name, params) {
        ("ep_goals", [op, f]) => goals(op, f),
        ("ep_order", [graph, root]) => {
            let dag = Dag::load(graph)?;
            Some(match dag.order(Some(id(root)?)) {
                Ok(order) => json!(["order", order]),
                Err(bad) => json!(bad),
            })
        }
        ("ep_witness", [goal, grants]) => witness(goal, grants),
        ("ep_frame", [all, writes, facts]) => frame(all, writes, facts),
        ("ep_balance", [max, debits, credits, fees]) => balance(max, debits, credits, fees),
        ("ep_lifetime", [nodes]) => lifetime(nodes),
        ("ep_queue", [goals, terms, checked]) => terms::queue(goals, terms, checked),
        ("ep_axioms" | "ep_infer" | "ep_failure", [terms, root, allow]) => {
            terms::report(name, terms, root, allow)
        }
        _ => None,
    }
}

pub(crate) fn run(name: &str, params: &[&Value]) -> R<Value> {
    decide(name, params).ok_or((27, 0))
}
