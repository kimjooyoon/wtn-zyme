use crate::{R, Value, gatereview::input::*, json, library::hash, tranche::Step};
use std::collections::{BTreeMap, BTreeSet};

mod read;
mod replay;

const STATE: &str = "[revision,balance,last]";
const EVENT: &str = "[0_read|1_debit|2_replay,pin,amount]";
const EVENTS: &str = "events:[op,pin,amount]*";

#[rustfmt::skip]
pub(crate) const STEPS: &[Step] = &[
    Step{id:1140,key:"ledger_refinement.read_proof_frontier",name:"lr_frontier",fields:&[STATE,"fields","keys","[field,key,visible|missing|hidden|stale,reply]*"],tags:"lr_frontier typed read coverage smallest uncovered domain",out:"[coverage_bp,frontier,mismatches]",after:None},
    Step{id:1141,key:"ledger_refinement.snapshot_field_projection",name:"lr_project",fields:&["[head,[[key,visible,balance,last]...]]","key","fields:revision|balance|last"],tags:"lr_project read snapshot minimal native field projection",out:"[head,key,fields,values|hidden|missing,seal]",after:None},
    Step{id:1142,key:"ledger_refinement.typed_query_resolution",name:"lr_query",fields:&["projection","[pin,key,field]","live_head"],tags:"lr_query resolve query hidden missing stale",out:"[value,n]|[missing|hidden|refresh]",after:Some(1141)},
    Step{id:1143,key:"ledger_refinement.effect_free_read_plan",name:"lr_pure",fields:&["before:[ledger,permissions,cache]sha256","[id,read|cache_read|debit|replay,after|null]*"],tags:"lr_pure effect free read plan permissions persistent mutation",out:"[read_ids,excluded]",after:Some(1142)},
    Step{id:1144,key:"ledger_refinement.write_footprint_inference",name:"lr_footprint",fields:&[EVENT],tags:"lr_footprint write guards refusal changed keys branch reads",out:"[reads,writes,branch_footprints]",after:None},
    Step{id:1145,key:"ledger_refinement.revision_conflict_explanation",name:"lr_conflicts",fields:&[EVENT,"head","[revision,changed_fields]*"],tags:"lr_conflicts pin conflict overlapping keys review revision",out:"[current|review|gap,overlap,missing_revision]",after:Some(1144)},
    Step{id:1146,key:"ledger_refinement.commitment_headroom",name:"lr_capacity",fields:&["payer","limit","[id,payer,offer|cancelled|transfer,stake,proved]*"],tags:"lr_capacity gross commitment cancelled unproved double headroom",out:"[gross,remaining,overage]",after:Some(1144)},
    Step{id:1147,key:"ledger_refinement.atomic_batch_preflight",name:"lr_atomic",fields:&[STATE,EVENTS],tags:"lr_atomic atomic serial batch first refusal rollback",out:"[post,state]|[blocked,index0,state,reason]",after:Some(1144)},
    Step{id:1148,key:"ledger_refinement.replay_checkpoint_choice",name:"lr_checkpoint",fields:&[STATE,EVENTS,"[count,state,receipt_sha256]*"],tags:"lr_checkpoint replay checkpoint receipt original prefix equivalent",out:"[start,remaining_events,final]",after:Some(1146)},
    Step{id:1149,key:"ledger_refinement.prefix_induction_resume",name:"lr_induct",fields:&[STATE,EVENTS,"[0,state,receipt_sha256]|null","retained:[step1,prior_sha,ok,state]*","new:steps"],tags:"lr_induct induction base step prefix continuation witness gap",out:"[covered|missing|counterexample,checkpoint,next]",after:Some(1148)},
];

type State = [u64; 3];

fn triple(v: &Value) -> Option<State> {
    let [a, b, c] = row(v)?;
    Some([nat(a)?, nat(b)?, nat(c)?])
}

fn event(v: &Value) -> Option<State> {
    let [op, pin, amount] = triple(v)?;
    matches!((op, amount), (0, 0) | (1 | 2, 1..)).then_some([op, pin, amount])
}

fn step(state: State, [op, pin, amount]: State) -> Result<State, &'static str> {
    let [rev, balance, last] = state;
    match op {
        2 if pin + 1 != rev => Err("stale"),
        2 if amount != last => Err("receipt"),
        2 => Ok(state),
        _ if pin != rev => Err("stale"),
        0 => Ok(state),
        1 if amount > balance => Err("balance"),
        1 => Ok([rev + 1, balance - amount, amount]),
        _ => Err("operation"),
    }
}

fn field(v: &Value) -> Option<&str> {
    v.as_str()
        .filter(|f| matches!(*f, "revision" | "balance" | "last"))
}

fn fields(v: &Value) -> Option<Vec<&str>> {
    let mut out = vec![];
    for f in list(v, 3)? {
        let f = field(f)?;
        if out.contains(&f) {
            return None;
        }
        out.push(f);
    }
    (!out.is_empty()).then_some(out)
}

fn keys(op: u64) -> ([&'static str; 2], Vec<&'static str>) {
    let second = if op == 2 { "last" } else { "balance" };
    let reads = ["revision", second];
    let writes = if op == 1 {
        vec!["revision", "balance", "last"]
    } else {
        vec![]
    };
    (reads, writes)
}

fn footprint(cmd: &Value) -> Option<Value> {
    let [op, _, _] = event(cmd)?;
    let (reads, writes) = keys(op);
    let mut paths = vec![json!(["stale", ["revision"], []])];
    if op != 0 {
        paths.push(json!([
            if op == 2 { "receipt" } else { "balance" },
            reads,
            []
        ]));
    }
    paths.push(json!(["success", reads, writes]));
    Some(json!([reads, writes, paths]))
}

fn conflicts(cmd: &Value, head: &Value, changes: &Value) -> Option<Value> {
    let [op, pin, _] = event(cmd)?;
    let pin = pin + u64::from(op == 2);
    let head = nat(head)?;
    let (reads, writes) = keys(op);
    let mut overlap = BTreeSet::new();
    let mut revisions = Ids::new();
    for item in list(changes, LIMIT)? {
        let [rev, keys] = row(item)?;
        let rev = nat(rev)?;
        if rev <= pin || rev > head || !revisions.insert(rev) {
            return None;
        }
        for f in fields(keys)? {
            if reads.contains(&f) || writes.contains(&f) {
                overlap.insert(f);
            }
        }
    }
    if head == pin {
        return Some(json!(["current", [], null]));
    }
    let mut next = pin + 1;
    for rev in revisions {
        if rev != next {
            break;
        }
        next += 1;
    }
    Some(if next <= head {
        json!(["gap", overlap, next])
    } else {
        json!(["review", overlap, null])
    })
}

fn capacity(payer: &Value, limit: &Value, history: &Value) -> Option<Value> {
    let (payer, limit) = (id(payer)?, nat(limit)?);
    let mut seen = Ids::new();
    let mut gross = 0u64;
    for record in list(history, 256)? {
        let [key, who, kind, stake, proved] = row(record)?;
        let (who, stake, proved) = (id(who)?, nat(stake)?, proved.as_bool()?);
        if !seen.insert(id(key)?) {
            return None;
        }
        match kind.as_str()? {
            "offer" | "cancelled" => {
                if who == payer {
                    gross = gross.checked_add(stake * if proved { 1 } else { 2 })?;
                }
            }
            "transfer" => {}
            _ => return None,
        }
    }
    Some(json!([
        gross,
        limit.saturating_sub(gross),
        gross.saturating_sub(limit)
    ]))
}

fn atomic(base: &Value, commands: &Value) -> Option<Value> {
    let state = triple(base)?;
    let events = list(commands, LIMIT)?
        .iter()
        .map(event)
        .collect::<Option<Vec<_>>>()?;
    if events.is_empty() {
        return None;
    }
    let mut next = state;
    for (i, cmd) in events.into_iter().enumerate() {
        match step(next, cmd) {
            Ok(after) => next = after,
            Err(reason) => return Some(json!(["blocked", i, state, reason])),
        }
    }
    Some(json!(["post", next]))
}

fn decide(name: &str, params: &[&Value]) -> Option<Value> {
    match (name, params) {
        ("lr_frontier", [s, f, k, c]) => read::frontier(s, f, k, c),
        ("lr_project", [s, k, f]) => read::project(s, k, f),
        ("lr_query", [p, q, h]) => read::resolve(p, q, h),
        ("lr_pure", [s, v]) => read::pure(s, v),
        ("lr_footprint", [cmd]) => footprint(cmd),
        ("lr_conflicts", [cmd, h, c]) => conflicts(cmd, h, c),
        ("lr_capacity", [p, l, v]) => capacity(p, l, v),
        ("lr_atomic", [s, c]) => atomic(s, c),
        ("lr_checkpoint", [s, c, p]) => replay::checkpoint(s, c, p),
        ("lr_induct", [s, c, b, prev, more]) => replay::induct(s, c, b, prev, more),
        _ => None,
    }
}

pub(crate) fn run(name: &str, params: &[&Value]) -> R<Value> {
    decide(name, params).ok_or((27, 0))
}
