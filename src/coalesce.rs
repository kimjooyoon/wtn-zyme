use crate::{R, Value, json, tranche::Step};
use std::collections::{BTreeMap, BTreeSet};

mod delivery;
pub(crate) mod wire;
use wire::{bounded, id, row, rows};

const READS: &str = "reads:[ticket,scope,rev,key,payload]*";
const SEALED: &str = "sealed:[job,scope,rev,key,payload,handle]";
const DONE: &str = "done:[job,scope,rev,key,payload,handle]*";

#[rustfmt::skip]
pub(crate) const STEPS: &[Step] = &[
    Step {
        id: 1060, key: "queue_coalescing.single_flight_read", name: "q_flight",
        fields: &[READS],
        tags: "q_flight single flight scope revision payload identity exact waiter",
        out: "[ticket,first_ticket_job]*", after: None,
    },
    Step {
        id: 1061, key: "queue_coalescing.scope_batch_partition", name: "q_pack",
        fields: &[READS, "bytes_per_ticket[]", "batch_cap:1..1048576"],
        tags: "q_pack scope batch byte cap positions duplicate",
        out: "[scope,revision,bytes,[[job,positions0]]]*", after: Some(1060),
    },
    Step {
        id: 1062, key: "queue_coalescing.scope_epoch_fence", name: "q_epoch",
        fields: &[READS, "issued_generation[]", "live:[scope,generation]*"],
        tags: "q_epoch waiter scope epoch refresh delivery fence",
        out: "[eligible,[ticket,generation]*]", after: Some(1060),
    },
    Step {
        id: 1063, key: "queue_coalescing.bulk_ticket_status", name: "q_tickets",
        fields: &[READS, DONE],
        tags: "q_tickets pending completed results reverse ticket job",
        out: "[[ticket,handle]*,pending]", after: Some(1060),
    },
    Step {
        id: 1064, key: "queue_coalescing.waiter_withdrawal", name: "q_withdraw",
        fields: &[READS, "cancelled_tickets[]"],
        tags: "q_withdraw withdraw read waiter replacement leader",
        out: "[leader|null,live,disposable]", after: Some(1060),
    },
    Step {
        id: 1065, key: "queue_coalescing.admission_preview", name: "q_admit",
        fields: &["active:reads|[]", READS, "free_jobs", "free_waiters"],
        tags: "q_admit admission queue slots limit prefix defer",
        out: "[[ticket,job]*,deferred]", after: Some(1060),
    },
    Step {
        id: 1066, key: "queue_coalescing.sealed_result_join", name: "q_late",
        fields: &["late:[ticket,scope,rev,key,payload]", SEALED],
        tags: "q_late sealed late join reader revision handle",
        out: "[ticket,reuse|new,handle|job]", after: Some(1063),
    },
    Step {
        id: 1067, key: "queue_coalescing.fragment_resume", name: "q_fragment",
        fields: &[READS, SEALED, "ticket", "body:lower_hex", "cursor:[ticket,offset,pin]|null", "take:1..4096", "accepted_bytes"],
        tags: "q_fragment fragment partial blocked cursor waiter resume",
        out: "[offered_hex,cursor,finished]", after: Some(1063),
    },
    Step {
        id: 1068, key: "queue_coalescing.projection_union", name: "q_union",
        fields: &[READS, "fields_by_ticket:id[][]"],
        tags: "q_union projection union private field masks overlap",
        out: "[[job,fields]*,[ticket,job,indices0]*]", after: Some(1061),
    },
    Step {
        id: 1069, key: "queue_coalescing.drain_watermark", name: "q_drain",
        fields: &[READS, "accepted_count_at_close", DONE],
        tags: "q_drain drain shutdown watermark unfinished admission",
        out: "[safe,unfinished_jobs,deferred]", after: Some(1063),
    },
];

pub(crate) fn run(name: &str, params: &[&Value]) -> R<Value> {
    match (name, params) {
        ("q_flight", [r]) => flight(r),
        ("q_pack", [r, bytes, cap]) => pack(r, bytes, cap),
        ("q_epoch", [r, issued, live]) => epoch(r, issued, live),
        ("q_tickets", [r, done]) => delivery::status(r, done, None),
        ("q_withdraw", [r, cancelled]) => withdraw(r, cancelled),
        ("q_admit", [active, r, jobs, waiters]) => admit(active, r, jobs, waiters),
        ("q_late", [late, seal]) => delivery::late(late, seal),
        ("q_fragment", [r, seal, ticket, body, cursor, take, accepted]) => {
            delivery::fragment(r, seal, ticket, body, cursor, take, accepted)
        }
        ("q_union", [r, fields]) => projection(r, fields),
        ("q_drain", [r, mark, done]) => delivery::status(r, done, Some(mark)),
        _ => None,
    }
    .ok_or((27, 0))
}

type Read = (u64, u64, u64, u64);

fn identity(s: &Value, r: &Value, k: &Value, p: &Value) -> Option<Read> {
    Some((id(s)?, r.as_u64()?, id(k)?, p.as_u64()?))
}

#[derive(Clone, Copy)]
struct Ticket {
    id: u64,
    read: Read,
    job: u64,
}

fn read(v: &Value) -> Option<(u64, Read)> {
    let [ticket, s, r, k, p] = row(v)?;
    Some((id(ticket)?, identity(s, r, k, p)?))
}

fn queue(v: &Value, min: usize) -> Option<Vec<Ticket>> {
    let mut seen = BTreeSet::new();
    let mut jobs = BTreeMap::new();
    rows(v, min, 64)?
        .iter()
        .map(|r| {
            let (id, read) = read(r)?;
            let job = *jobs.entry(read).or_insert(id);
            seen.insert(id).then_some(Ticket { id, read, job })
        })
        .collect()
}

fn flight(r: &Value) -> Option<Value> {
    let map: Vec<_> = queue(r, 1)?.iter().map(|t| [t.id, t.job]).collect();
    Some(json!(map))
}

fn pack(r: &Value, sizes: &Value, cap: &Value) -> Option<Value> {
    let cap = bounded(cap, 1, 1 << 20)?;
    let tickets = queue(r, 1)?;
    let mut positions = BTreeMap::<u64, (u64, Vec<usize>)>::new();
    let bytes = rows(sizes, tickets.len(), tickets.len())?;
    for (i, (t, n)) in tickets.iter().zip(bytes).enumerate() {
        let n = bounded(n, 1, cap)?;
        let (size, indices) = positions.entry(t.job).or_insert((n, Vec::new()));
        if *size != n {
            return None;
        }
        indices.push(i);
    }
    let mut open = BTreeMap::<(u64, u64), usize>::new();
    let mut batches: Vec<Batch> = vec![];
    for t in tickets.into_iter().filter(|t| t.id == t.job) {
        let (s, r, _, _) = t.read;
        let (size, indices) = positions.remove(&t.id)?;
        let i = match open.get(&(s, r)) {
            Some(&at) if batches[at].bytes + size <= cap => at,
            _ => {
                let at = batches.len();
                open.insert((s, r), at);
                batches.push(Batch {
                    scope: s,
                    revision: r,
                    bytes: 0,
                    jobs: vec![],
                });
                at
            }
        };
        batches[i].bytes += size;
        batches[i].jobs.push((t.job, indices));
    }
    Some(Value::Array(
        batches
            .into_iter()
            .map(|b| json!([b.scope, b.revision, b.bytes, b.jobs]))
            .collect(),
    ))
}

struct Batch {
    scope: u64,
    revision: u64,
    bytes: u64,
    jobs: Vec<(u64, Vec<usize>)>,
}

fn epoch(r: &Value, issued: &Value, live: &Value) -> Option<Value> {
    let tickets = queue(r, 1)?;
    let mut generations = BTreeMap::new();
    for pair in rows(live, 1, 64)? {
        let [scope, generation] = row(pair)?;
        if generations.insert(id(scope)?, id(generation)?).is_some() {
            return None;
        }
    }
    let mut eligible = vec![];
    let mut refresh = vec![];
    let mut leaders = BTreeMap::new();
    for (t, prior) in tickets
        .iter()
        .zip(rows(issued, tickets.len(), tickets.len())?)
    {
        let now = *generations.get(&t.read.0)?;
        let issued = bounded(prior, 1, now)?;
        let first = *leaders.entry(t.job).or_insert(issued);
        if issued == now && first == now {
            eligible.push(t.id)
        } else {
            refresh.push([t.id, now])
        }
    }
    Some(json!([eligible, refresh]))
}

fn members(r: &Value) -> Option<Vec<Ticket>> {
    let tickets = queue(r, 1)?;
    tickets
        .iter()
        .all(|t| t.job == tickets[0].job)
        .then_some(tickets)
}

fn withdraw(r: &Value, cancelled: &Value) -> Option<Value> {
    let tickets = members(r)?;
    let mut removed = BTreeSet::new();
    for v in rows(cancelled, 1, tickets.len())? {
        let id = id(v)?;
        if !tickets.iter().any(|t| t.id == id) || !removed.insert(id) {
            return None;
        }
    }
    let live: Vec<_> = tickets
        .iter()
        .map(|t| t.id)
        .filter(|t| !removed.contains(t))
        .collect();
    Some(json!([live.first(), live, live.is_empty()]))
}

fn admit(active: &Value, r: &Value, jobs: &Value, waiters: &Value) -> Option<Value> {
    let active = queue(active, 0)?;
    let waiting = queue(r, 1)?;
    let mut map: BTreeMap<_, _> = active.iter().map(|t| (t.read, t.job)).collect();
    let limit = map.len() + bounded(jobs, 0, 64 - map.len() as u64)? as usize;
    let seats = bounded(waiters, 0, 64 - active.len() as u64)? as usize;
    if waiting.iter().any(|t| active.iter().any(|a| a.id == t.id)) {
        return None;
    }
    let mut accepted = vec![];
    for t in waiting.iter().take(seats) {
        if map.len() == limit && !map.contains_key(&t.read) {
            break;
        }
        accepted.push([t.id, *map.entry(t.read).or_insert(t.id)]);
    }
    let deferred: Vec<_> = waiting[accepted.len()..].iter().map(|t| t.id).collect();
    Some(json!([accepted, deferred]))
}

fn projection(r: &Value, fields: &Value) -> Option<Value> {
    let tickets = queue(r, 1)?;
    let mut unions = BTreeMap::<u64, Vec<u64>>::new();
    let mut masks = vec![];
    for (t, want) in tickets
        .iter()
        .zip(rows(fields, tickets.len(), tickets.len())?)
    {
        let union = unions.entry(t.job).or_default();
        let mut private = vec![];
        let mut seen = BTreeSet::new();
        for field in rows(want, 1, 16)? {
            let f = id(field)?;
            if !seen.insert(f) {
                return None;
            }
            let at = union.iter().position(|x| *x == f).unwrap_or_else(|| {
                union.push(f);
                union.len() - 1
            });
            private.push(at);
        }
        masks.push((t.id, t.job, private));
    }
    Some(json!([unions.into_iter().collect::<Vec<_>>(), masks]))
}
