use crate::{R, Value, json, library::hash, tranche::Step};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) mod input;
mod metrics;
use input::*;

const DAG: &str = "[node,parents]*";

#[rustfmt::skip]
pub(crate) const STEPS: &[Step] = &[
    Step{id:1120,key:"gate_review.obligation_owner",name:"gate_owners",fields:&[DAG,"edits:ids","[node,check,owner]*"],tags:"gate_owners consumer anchor check responsibility footprint",out:"[check_owner_pairs,uncovered]",after:None},
    Step{id:1121,key:"gate_review.attestation_scope",name:"gate_scope",fields:&["expected:[repo,commit40,job,subject64,run]","recorded:scope","passed|failed|revoked|unknown"],tags:"gate_scope attestation pin run job subject",out:"[inspect,run]|[hold,reason]",after:None},
    Step{id:1122,key:"gate_review.forecast_vector",name:"gate_forecast",fields:&["[edge,time|memory|bytes|calls,lo_bp,hi_bp]*","[edge,metric,before,after]*"],tags:"gate_forecast prediction direction regression bounds",out:"[within|review,deltas,exceptions]",after:Some(1120)},
    Step{id:1123,key:"gate_review.uncertainty_band",name:"gate_band",fields:&["paired:[sample,before,after]*<=128"],tags:"gate_band paired uncertainty range three percent",out:"[stable|regression|inconclusive,min_bp,max_bp]",after:Some(1122)},
    Step{id:1124,key:"gate_review.incremental_ci",name:"gate_ci",fields:&[DAG,"changed:ids","reusable:ids"],tags:"gate_ci incremental affected invalidation dependency runtime",out:"ordered_dirty_checks",after:Some(1120)},
    Step{id:1125,key:"gate_review.job_unify",name:"gate_jobs",fields:&["[job,check,source64,runner,target,ordered_flags,load]*"],tags:"gate_jobs equivalent job scope flags runner load",out:"[representative,aliases]*",after:Some(1124)},
    Step{id:1126,key:"gate_review.agent_lease",name:"gate_lease",fields:&["job","now","[job,owner,epoch,until]|null","[job,owner,epoch,duration]*"],tags:"gate_lease single lease claimant expiry race",out:"[retained|candidate|idle,lease|null]",after:Some(1125)},
    Step{id:1127,key:"gate_review.priority_inherit",name:"gate_priority",fields:&[DAG,"[job,priority,cost]*"],tags:"gate_priority queue inherit priority dependency waiter",out:"[job,effective_priority]*",after:Some(1126)},
    Step{id:1128,key:"gate_review.rollback_cut",name:"gate_rollback",fields:&[DAG,"accepted:ids","revoked:ids"],tags:"gate_rollback revocation descendants complete decile rollback",out:"[invalidated,remaining,decile]",after:Some(1121)},
    Step{id:1129,key:"gate_review.gate_stream",name:"gate_stream",fields:&["stream","[stream,seq,sha256]|null","feed:[seq,gate,passed|failed|revoked|unknown]*"],tags:"gate_stream gate notice cursor gaps replay duplicate",out:"[caught_up|gap|conflict,notices,cursor,next]",after:Some(1128)},
];

fn dirty(dag: &Dag, mut changed: Ids) -> Option<Vec<Id>> {
    let mut selected = vec![];
    for k in dag.order(None).ok()? {
        if changed.contains(&k) || dag.deps[&k].iter().any(|p| changed.contains(p)) {
            changed.insert(k);
            selected.push(k);
        }
    }
    Some(selected)
}

fn owners(graph: &Value, edits: &Value, anchors: &Value) -> Option<Value> {
    let dag = Dag::load(graph)?;
    let affected = dirty(&dag, dag.subset(edits)?)?;
    let mut missing: Ids = affected.iter().copied().collect();
    let mut people = BTreeMap::new();
    let mut links = BTreeSet::new();
    let mut checks = BTreeMap::new();
    for a in list(anchors, 256)? {
        let [k, t, o] = row(a)?;
        let (k, t, o) = (id(k)?, id(t)?, id(o)?);
        if !dag.deps.contains_key(&k)
            || !links.insert((k, t))
            || people.insert(t, o).is_some_and(|prev| prev != o)
        {
            return None;
        }
        if affected.contains(&k) {
            missing.remove(&k);
            checks.insert(t, o);
        }
    }
    Some(json!([checks.into_iter().collect::<Vec<_>>(), missing]))
}

fn scope(expected: &Value, recorded: &Value, status: &Value) -> Option<Value> {
    for x in [expected, recorded] {
        let [repo, commit, job, subject, run] = row(x)?;
        id(repo)?;
        hex(commit, 40)?;
        atom(job)?;
        hex(subject, 64)?;
        id(run)?;
    }
    let result = match status.as_str()? {
        "passed" if expected == recorded => json!(["inspect", expected[4]]),
        "passed" => json!(["hold", "scope"]),
        "failed" | "revoked" | "unknown" => json!(["hold", status]),
        _ => return None,
    };
    Some(result)
}

fn jobs(v: &Value) -> Option<Value> {
    let mut groups = BTreeMap::new();
    let mut seen = Ids::new();
    for record in list(v, LIMIT)? {
        let [key, check, source, runner, target, flags, load] = row(record)?;
        let key = id(key)?;
        if !seen.insert(key) {
            return None;
        }
        let flags = list(flags, 16)?
            .iter()
            .map(atom)
            .collect::<Option<Vec<_>>>()?;
        let scope = (
            id(check)?,
            hex(source, 64)?,
            atom(runner)?,
            atom(target)?,
            flags,
        );
        groups
            .entry(scope)
            .or_insert_with(Vec::new)
            .push((nat(load)?, key));
    }
    let mut plan = Vec::new();
    for mut aliases in groups.into_values() {
        aliases.sort_unstable();
        plan.push((
            aliases[0].1,
            aliases
                .into_iter()
                .skip(1)
                .map(|(_, k)| k)
                .collect::<Vec<_>>(),
        ));
    }
    plan.sort_unstable();
    Some(json!(plan))
}

fn lease(job: &Value, now: &Value, current: &Value, claims: &Value) -> Option<Value> {
    let (job, now) = (id(job)?, nat(now)?);
    let (epoch, active) = if current.is_null() {
        (0, false)
    } else {
        let [j, owner, epoch, until] = row(current)?;
        id(owner)?;
        if id(j)? != job {
            return None;
        }
        (id(epoch)?, id(until)? > now)
    };
    let mut contenders = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for c in list(claims, LIMIT)? {
        let [j, worker, ticket, duration] = row(c)?;
        let (j, worker, ticket, duration) = (id(j)?, id(worker)?, nat(ticket)?, id(duration)?);
        if !seen.insert((j, worker)) {
            return None;
        }
        if j == job && ticket == epoch && now + duration <= MAX && epoch < MAX {
            contenders.insert(worker, now + duration);
        }
    }
    Some(if active {
        json!(["retained", current])
    } else if let Some((worker, until)) = contenders.first_key_value() {
        json!(["candidate", [job, worker, epoch + 1, until]])
    } else {
        json!(["idle", null])
    })
}

fn priority(graph: &Value, queue: &Value) -> Option<Value> {
    let dag = Dag::load(graph)?;
    let order = dag.order(None).ok()?;
    let mut jobs = BTreeMap::new();
    for item in list(queue, LIMIT)? {
        let [job, level, cost] = row(item)?;
        let job = id(job)?;
        if !dag.deps.contains_key(&job) || jobs.insert(job, (nat(level)?, nat(cost)?)).is_some() {
            return None;
        }
    }
    if jobs.len() != order.len() {
        return None;
    }
    for k in order.iter().rev() {
        let level = jobs[k].0;
        for p in &dag.deps[k] {
            let parent = jobs.get_mut(p)?;
            parent.0 = parent.0.max(level);
        }
    }
    let mut plan = Vec::new();
    while !jobs.is_empty() {
        let (&k, &(level, _)) = jobs
            .iter()
            .filter(|&(k, _)| dag.deps[k].iter().all(|p| !jobs.contains_key(p)))
            .min_by_key(|&(k, &(level, cost))| (std::cmp::Reverse(level), cost, *k))?;
        jobs.remove(&k);
        plan.push((k, level));
    }
    Some(json!(plan))
}

fn rollback(graph: &Value, accepted: &Value, revoked: &Value) -> Option<Value> {
    let dag = Dag::load(graph)?;
    let mut active = dag.subset(accepted)?;
    if active
        .iter()
        .any(|k| dag.deps[k].iter().any(|p| !active.contains(p)))
    {
        return None;
    }
    let mut removed = vec![];
    for k in dirty(&dag, dag.subset(revoked)?)? {
        if active.remove(&k) {
            removed.push(k);
        }
    }
    Some(json!([
        removed,
        active,
        active.len() * 10 / dag.deps.len() * 10
    ]))
}

fn stream(name: &Value, ack: &Value, feed: &Value) -> Option<Value> {
    let name = id(name)?;
    let (last, pin) = if ack.is_null() {
        (0, None)
    } else {
        let [subject, n, sha] = row(ack)?;
        if id(subject)? != name {
            return None;
        }
        (nat(n)?, Some(hex(sha, 64)?))
    };
    let mut records = BTreeMap::new();
    let mut conflict = false;
    for event in list(feed, 128)? {
        let [seq, gate, decision] = row(event)?;
        let (seq, gate, state) = (id(seq)?, id(gate)?, decision.as_str()?);
        if !matches!(state, "passed" | "failed" | "revoked" | "unknown") {
            return None;
        }
        let entry = (gate, state);
        conflict |= records.insert(seq, entry).is_some_and(|prev| prev != entry);
    }
    let mut notices = vec![];
    let mut prior = BTreeMap::new();
    let mut seq = 0;
    let mut digest = hash(&json!(["zyme.gate", 1, name]));
    let mut bound = last == 0 && pin.is_none_or(|p| p == digest);
    for (&n, &(gate, state)) in &records {
        if n != seq + 1 {
            break;
        }
        seq = n;
        digest = hash(&json!([digest, n, gate, state]));
        if seq == last {
            bound = pin == Some(digest.as_str());
        }
        if prior.insert(gate, state) != Some(state) && n > last {
            notices.push((n, gate, state));
        }
    }
    if !bound || conflict {
        return Some(json!(["conflict", [], ack, null]));
    }
    let status = if seq < records.len() as u64 {
        "gap"
    } else {
        "caught_up"
    };
    Some(json!([status, notices, [name, seq, digest], seq + 1]))
}

fn decide(name: &str, params: &[&Value]) -> Option<Value> {
    match (name, params) {
        ("gate_owners", [g, e, a]) => owners(g, e, a),
        ("gate_scope", [a, b, s]) => scope(a, b, s),
        ("gate_forecast", [f, o]) => metrics::forecast(f, o),
        ("gate_band", [v]) => metrics::band(v),
        ("gate_ci", [g, c, v]) => {
            let dag = Dag::load(g)?;
            let mut changed = dag.subset(c)?;
            let valid = dag.subset(v)?;
            changed.extend(dag.deps.keys().filter(|k| !valid.contains(*k)));
            Some(json!(dirty(&dag, changed)?))
        }
        ("gate_jobs", [v]) => jobs(v),
        ("gate_lease", [a, b, c, d]) => lease(a, b, c, d),
        ("gate_priority", [a, b]) => priority(a, b),
        ("gate_rollback", [a, b, c]) => rollback(a, b, c),
        ("gate_stream", [a, b, c]) => stream(a, b, c),
        _ => None,
    }
}

pub(crate) fn run(name: &str, params: &[&Value]) -> R<Value> {
    decide(name, params).ok_or((27, 0))
}
