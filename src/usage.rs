use crate::{R, Value, json, tranche::Step};
use std::collections::{BTreeMap, BTreeSet};

mod batch;

const LIMIT: usize = 256;
const PAID: &str = "paid:[order,octets_id,consumer,revision]";
const TRACE: &str = "host:[id,read|preview|proof|report|use,[order,octets_id,consumer,revision]]*";
const EVENTS: &str = "host:[id,[order,octets_id,consumer,revision]]*";
const SCOPE: &str = "[market,session,actor0,now]";
const READ: &str = "read:[market,session,actor,order,until_excl,revoked?]*";
const BATCH: &[&str] = &[
    "slots:[order,octets_id,consumer,rev]*",
    "host:[id,binding]*",
    "use_resume.checkpoint|null",
    "edges:[src0,dst0]*",
];

pub(crate) const STEPS: &[Step] = &[
    Step {
        id: 840,
        key: "consumption_check.payment_fact_projection",
        name: "use_payment",
        fields: &[
            "original_order",
            "verified:[paid|not_paid|unknown,[order,octets_id,consumer,revision]]*",
        ],
        tags: "use_payment verified receipt original order unknown consumption",
        out: "{paid:binding,use:unknown,grant:false}|null",
        after: None,
    },
    Step {
        id: 841,
        key: "consumption_check.host_event_normalization",
        name: "use_host",
        fields: &[TRACE, "claims:[id,op,binding]*"],
        tags: "use_host trusted trace preview proof caller report",
        out: "[id,binding]*",
        after: None,
    },
    Step {
        id: 842,
        key: "consumption_check.order_content_join",
        name: "use_match",
        fields: &[PAID, "host_use:binding|null"],
        tags: "use_match paid original octets consumer revision identity",
        out: "[used,grant=false]",
        after: Some(841),
    },
    Step {
        id: 843,
        key: "consumption_check.consumption_event_dedup",
        name: "use_dedup",
        fields: &["saved:[id,binding]*", EVENTS],
        tags: "use_dedup event identity restart duplicate conflict",
        out: "[id,binding]*",
        after: Some(842),
    },
    Step {
        id: 844,
        key: "consumption_check.dependent_use_invalidation",
        name: "use_invalidate",
        fields: BATCH,
        tags: "use_invalidate replaced input dependent steps stale reuse",
        out: "{affected:slots,needs_use:slots,reused:slots}",
        after: Some(843),
    },
    Step {
        id: 845,
        key: "consumption_check.missing_use_query",
        name: "use_missing",
        fields: BATCH,
        tags: "use_missing host event queries repeated order",
        out: "host_event_queries:binding*",
        after: Some(840),
    },
    Step {
        id: 846,
        key: "consumption_check.consumer_work_routing",
        name: "use_route",
        fields: BATCH,
        tags: "use_route worker assignments completed pending inputs",
        out: "[consumer,completed_slots,pending_slots]*",
        after: Some(844),
    },
    Step {
        id: 847,
        key: "consumption_check.partial_batch_resume",
        name: "use_resume",
        fields: BATCH,
        tags: "use_resume sparse unfinished batch positions cursor checkpoint",
        out: "{cursor:slot0|null,pending:slots,checkpoint:[slots,events,slot_ids_or_null,edges]}",
        after: Some(846),
    },
    Step {
        id: 848,
        key: "consumption_check.receipt_capability_firewall",
        name: "use_firewall",
        fields: &[PAID, SCOPE, READ],
        tags: "use_firewall named receipt expired revoked read grant identity",
        out: "{host,read:orders,paid_visible:bool,grant:false}",
        after: Some(840),
    },
    Step {
        id: 849,
        key: "consumption_check.downstream_use_isolation",
        name: "use_export",
        fields: &[
            BATCH[0],
            BATCH[1],
            BATCH[2],
            BATCH[3],
            SCOPE,
            READ,
            "export:order*",
        ],
        tags: "use_export downstream summary no delegation scope",
        out: "{to,confirmed,own,visible:orders,added:[]}",
        after: Some(848),
    },
];

fn rows(v: &Value) -> Option<&[Value]> {
    let list = v.as_array()?;
    (list.len() <= LIMIT).then_some(list)
}

fn row<const N: usize>(v: &Value) -> Option<&[Value; N]> {
    v.as_array()?.as_slice().try_into().ok()
}

fn number(v: &Value) -> Option<u64> {
    v.as_u64().filter(|&n| n <= 1_000_000_000)
}

fn id(v: &Value) -> Option<u64> {
    number(v).filter(|&n| n > 0)
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
struct Binding {
    order: u64,
    octets: u64,
    consumer: u64,
    revision: u64,
}

impl Binding {
    fn read(v: &Value) -> Option<Self> {
        let [order, octets, consumer, revision] = row(v)?;
        Some(Self {
            order: id(order)?,
            octets: id(octets)?,
            consumer: id(consumer)?,
            revision: id(revision)?,
        })
    }

    fn wire(self) -> [u64; 4] {
        [self.order, self.octets, self.consumer, self.revision]
    }
}

fn payment(original: &Value, receipts: &Value) -> Option<Value> {
    let order = id(original)?;
    let mut seen = BTreeSet::new();
    let mut fact = Value::Null;
    for receipt in rows(receipts)? {
        let [status, subject] = row(receipt)?;
        let b = Binding::read(subject)?;
        if !seen.insert(b.order) {
            return None;
        }
        match status.as_str()? {
            "paid" if b.order == order => {
                fact = json!({"paid":b.wire(),"use":"unknown","grant":false});
            }
            "paid" | "not_paid" | "unknown" => {}
            _ => return None,
        }
    }
    Some(fact)
}

type Events = BTreeMap<u64, Binding>;

fn merge(events: &mut Events, event: u64, b: Binding) -> Option<()> {
    if events.insert(event, b).is_some_and(|old| old != b) || events.len() > LIMIT {
        return None;
    }
    Some(())
}

fn events(v: &Value) -> Option<Events> {
    let mut out = Events::new();
    for entry in rows(v)? {
        let [event, subject] = row(entry)?;
        merge(&mut out, id(event)?, Binding::read(subject)?)?;
    }
    Some(out)
}

fn records(events: &Events) -> Vec<(u64, [u64; 4])> {
    events.iter().map(|(&key, b)| (key, b.wire())).collect()
}

fn trace(entry: &Value) -> Option<(u64, &str, Binding)> {
    let [event, op, subject] = row(entry)?;
    let kind = op.as_str()?;
    match kind {
        "read" | "preview" | "proof" | "report" | "use" => {
            Some((id(event)?, kind, Binding::read(subject)?))
        }
        _ => None,
    }
}

fn normalize(host: &Value, claims: &Value) -> Option<Value> {
    for entry in rows(claims)? {
        trace(entry)?;
    }
    let mut seen = BTreeMap::new();
    let mut used = Events::new();
    for entry in rows(host)? {
        let (key, op, b) = trace(entry)?;
        if seen.insert(key, (op, b)).is_some_and(|old| old != (op, b)) {
            return None;
        }
        if op == "use" {
            used.insert(key, b);
        }
    }
    Some(json!(records(&used)))
}

struct Scope {
    actor: u64,
    read: BTreeSet<u64>,
}

impl Scope {
    fn live(host: &Value, grants: &Value) -> Option<Self> {
        let [market, session, actor, now] = row(host)?;
        let principal = (id(market)?, id(session)?, number(actor)?);
        let now = number(now)?;
        let mut seen = BTreeSet::new();
        let mut read = BTreeSet::new();
        for grant in rows(grants)? {
            let [market, session, actor, order, until, revoked] = row(grant)?;
            let holder = (id(market)?, id(session)?, id(actor)?);
            let (order, until, revoked) = (id(order)?, id(until)?, revoked.as_bool()?);
            if !seen.insert((holder, order)) {
                return None;
            }
            if holder == principal && now < until && !revoked {
                read.insert(order);
            }
        }
        Some(Self {
            actor: principal.2,
            read,
        })
    }
}

fn preview(name: &str, params: &[&Value]) -> Option<Value> {
    match (name, params) {
        ("use_payment", [original, receipts]) => payment(original, receipts),
        ("use_host", [host, claims]) => normalize(host, claims),
        ("use_match", [paid, observed]) => {
            let b = Binding::read(paid)?;
            Some(json!([
                !observed.is_null() && Binding::read(observed)? == b,
                false
            ]))
        }
        ("use_dedup", [saved, observed]) => {
            let mut all = events(saved)?;
            for (key, b) in events(observed)? {
                merge(&mut all, key, b)?;
            }
            Some(json!(records(&all)))
        }
        ("use_firewall", [paid, host, grants]) => {
            let order = Binding::read(paid)?.order;
            let scope = Scope::live(host, grants)?;
            Some(
                json!({"host":host,"read":scope.read,"paid_visible":scope.read.contains(&order),"grant":false}),
            )
        }
        ("use_export", [slots, observed, saved, edges, host, grants, export]) => {
            let scope = Scope::live(host, grants)?;
            batch::Batch::check(slots, observed, saved, edges)?.summary(scope, export)
        }
        (_, [slots, observed, saved, edges]) => {
            batch::Batch::check(slots, observed, saved, edges)?.view(name)
        }
        _ => None,
    }
}

pub(crate) fn run(name: &str, params: &[&Value]) -> R<Value> {
    preview(name, params).ok_or((27, 0))
}
