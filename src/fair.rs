use crate::coalesce::wire::{Key, bounded, id, key, keys, row, rows, same_scope};
use crate::{R, Value, json, tranche::Step};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

mod schedule;
mod window;

const QUEUE: &str = "queue:[ticket,caller,[scope,key]]*";
const HELD: &str = "held:[[scope,key],ticket]*";

#[rustfmt::skip]
pub(crate) const STEPS: &[Step] = &[
    Step {
        id: 1100, key: "writer_fairness.ticket_status", name: "fair_status",
        fields: &[QUEUE, HELD],
        tags: "fair_status ticket status queue positions writers blockers oldest ready",
        out: "[[ticket,position1,blocker|null]*,oldest_ready|null]", after: None,
    },
    Step {
        id: 1101, key: "writer_fairness.reader_admission", name: "fair_read",
        fields: &["active_readers", "capacity:1..4096", "waiting:[ticket,bypassed,limit]|null", "offered"],
        tags: "fair_read parallel reader flood bypass bound writer turn",
        out: "[additional,bypassed,read|drain|writer]", after: Some(1100),
    },
    Step {
        id: 1102, key: "writer_fairness.capacity_notification", name: "fair_wake",
        fields: &["waiting_ticket", "capacity:1..64", "holders[]", "events:[register|release,ticket]*"],
        tags: "fair_wake registration release capacity notification lost wake",
        out: "[ticket,grant|wake|sleep,event1|null,free]", after: Some(1100),
    },
    Step {
        id: 1103, key: "writer_fairness.key_rotation", name: "fair_rotate",
        fields: &[QUEUE, HELD, "last_key|null", "turns:1..64"],
        tags: "fair_rotate round robin key hot cold ready heads",
        out: "[ordered_tickets,last_key|null]", after: Some(1100),
    },
    Step {
        id: 1104, key: "writer_fairness.deficit_carry", name: "fair_credit",
        fields: &["jobs:[ticket,[scope,key],cost]*", "credits:[key,carry,quantum]*"],
        tags: "fair_credit deficit round credits FIFO costs carry fairness",
        out: "[eligible,[key,carry,quantum]*,pending]", after: Some(1103),
    },
    Step {
        id: 1105, key: "writer_fairness.cancelled_head_removal", name: "fair_cancel",
        fields: &[QUEUE, "cancelled_head", "selected_ticket|null"],
        tags: "fair_cancel head removal selected cancel successor capacity",
        out: "[successor|null,released_slots]", after: Some(1100),
    },
    Step {
        id: 1106, key: "writer_fairness.parent_task_sharing", name: "fair_roots",
        fields: &["tree:[node,parent|null]*", "ready:[ticket,node]*", "last_root|null", "turns:1..64"],
        tags: "fair_roots parent fanout root turn cycle dispatch share",
        out: "[root,ticket]*", after: Some(1100),
    },
    Step {
        id: 1107, key: "writer_fairness.priority_aging", name: "fair_age",
        fields: &["jobs:[ticket,priority0..3,arrival]*", "now", "promotion_rounds"],
        tags: "fair_age priority aging deadline urgent promotions wait",
        out: "[ticket,deadline,promoted]", after: Some(1100),
    },
    Step {
        id: 1108, key: "writer_fairness.lock_order_plan", name: "fair_locks",
        fields: &["bundles:[ticket,[[scope,key]]]*"],
        tags: "fair_locks canonical lock acquisition order deadlock cycle",
        out: "[ticket,ordered_keys]*", after: Some(1100),
    },
    Step {
        id: 1109, key: "writer_fairness.starvation_explanation", name: "fair_miss",
        fields: &["[writers:1..64,window]", "dispatch:0_reader|writer_id[]", "ready:[writer,start0,end_exclusive]*|null"],
        tags: "fair_miss starvation ready interval grants missed window blocking owner",
        out: "[max_skips_by_writer,[start,end,writer,blocking_grant]|null]", after: Some(1101),
    },
];

pub(crate) fn run(name: &str, params: &[&Value]) -> R<Value> {
    match (name, params) {
        ("fair_status", [q, h]) => status(q, h),
        ("fair_read", [active, cap, wait, n]) => readers(active, cap, wait, n),
        ("fair_wake", [ticket, cap, held, events]) => wake(ticket, cap, held, events),
        ("fair_rotate", [q, h, last, n]) => rotate(q, h, last, n),
        ("fair_credit", [jobs, credits]) => schedule::credit(jobs, credits),
        ("fair_cancel", [q, ticket, selected]) => cancel(q, ticket, selected),
        ("fair_roots", [tree, jobs, last, n]) => schedule::roots(tree, jobs, last, n),
        ("fair_age", [jobs, now, limit]) => schedule::age(jobs, now, limit),
        ("fair_locks", [bundles]) => schedule::locks(bundles),
        ("fair_miss", [head, trace, ready]) => window::audit(head, trace, ready),
        _ => None,
    }
    .ok_or((27, 0))
}

type Queue = Vec<(u64, Key)>;

fn queue(v: &Value) -> Option<Queue> {
    let mut seen = BTreeSet::new();
    rows(v, 1, 64)?
        .iter()
        .map(|r| {
            let [ticket, caller, target] = row(r)?;
            id(caller)?;
            let ticket = id(ticket)?;
            seen.insert(ticket).then_some((ticket, key(target)?))
        })
        .collect()
}

fn holds(v: &Value, q: &Queue) -> Option<BTreeMap<Key, u64>> {
    let mut map = BTreeMap::new();
    for hold in rows(v, 0, 64)? {
        let [target, owner] = row(hold)?;
        let owner = id(owner)?;
        if q.iter().any(|t| t.0 == owner) || map.insert(key(target)?, owner).is_some() {
            return None;
        }
    }
    Some(map)
}

fn status(v: &Value, h: &Value) -> Option<Value> {
    let q = queue(v)?;
    let mut blockers = holds(h, &q)?;
    let mut status = vec![];
    let mut oldest = None;
    for (i, (ticket, key)) in q.into_iter().enumerate() {
        let blocker = blockers.insert(key, ticket);
        if blocker.is_none() && oldest.is_none() {
            oldest = Some(ticket);
        }
        status.push((ticket, i + 1, blocker));
    }
    Some(json!([status, oldest]))
}

fn readers(active: &Value, capacity: &Value, waiting: &Value, offered: &Value) -> Option<Value> {
    let cap = bounded(capacity, 1, 4096)?;
    let active = bounded(active, 0, cap)?;
    let free = (cap - active).min(bounded(offered, 0, 4096)?);
    if waiting.is_null() {
        return Some(json!([free, 0, "read"]));
    }
    let [ticket, bypassed, limit] = row(waiting)?;
    id(ticket)?;
    let limit = bounded(limit, 0, 4096)?;
    let used = bounded(bypassed, 0, limit)?;
    let grant = free.min(limit - used);
    let turn = if active + grant == 0 {
        "writer"
    } else if grant + used < limit {
        "read"
    } else {
        "drain"
    };
    Some(json!([grant, used + grant, turn]))
}

fn wake(ticket: &Value, capacity: &Value, holders: &Value, events: &Value) -> Option<Value> {
    let ticket = id(ticket)?;
    let capacity = bounded(capacity, 1, 64)? as usize;
    let mut active = BTreeSet::new();
    for h in rows(holders, 0, capacity)? {
        let h = id(h)?;
        if h == ticket || !active.insert(h) {
            return None;
        }
    }
    let mut registered = false;
    let mut at = None;
    let mut kind = "sleep";
    for (i, event) in rows(events, 1, active.len() + 1)?.iter().enumerate() {
        let [op, who] = row(event)?;
        let who = id(who)?;
        match op.as_str()? {
            "register" if who == ticket && !registered => registered = true,
            "release" if active.remove(&who) => {}
            _ => return None,
        }
        if registered && at.is_none() && active.len() < capacity {
            kind = if op == "register" { "grant" } else { "wake" };
            at = Some(i + 1);
        }
    }
    let free = capacity - active.len() - usize::from(at.is_some());
    registered.then(|| json!([ticket, kind, at, free]))
}

fn cancel(v: &Value, cancelled: &Value, selection: &Value) -> Option<Value> {
    let q = queue(v)?;
    let ticket = id(cancelled)?;
    let target = q.iter().find(|r| r.0 == ticket)?.1;
    let mut same = q.iter().filter(|r| r.1 == target).map(|r| r.0);
    if same.next() != Some(ticket) || !(selection.is_null() || id(selection)? == ticket) {
        return None;
    }
    Some(json!([same.next(), usize::from(!selection.is_null())]))
}

fn rotate(v: &Value, h: &Value, last: &Value, turns: &Value) -> Option<Value> {
    let q = queue(v)?;
    let holds = holds(h, &q)?;
    let mut groups = BTreeMap::<Key, VecDeque<u64>>::new();
    for (ticket, target) in q {
        if !holds.contains_key(&target) {
            groups.entry(target).or_default().push_back(ticket);
        }
    }
    let mut cursor = if last.is_null() {
        None
    } else {
        Some(key(last)?)
    };
    let mut out = vec![];
    for _ in 0..bounded(turns, 1, 64)? {
        let Some((k, line)) = schedule::next(&mut groups, cursor) else {
            break;
        };
        cursor = Some(k);
        out.push(line.pop_front()?);
        if line.is_empty() {
            groups.remove(&k);
        }
    }
    Some(json!([out, cursor]))
}
