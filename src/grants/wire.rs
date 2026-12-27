use super::*;
use crate::{R, Value, json};

pub(crate) struct Step {
    pub id: u16,
    pub key: &'static str,
    pub name: &'static str,
    pub n: usize,
    pub tags: &'static str,
    pub out: &'static str,
    pub after: Option<u16>,
}

#[rustfmt::skip]
pub(crate) const STEPS:&[Step]=&[
    Step{id:780,key:"grant_snapshot.host_identity_binding",name:"reader_scope",n:1,tags:"reader_scope host identity anonymous actor session",out:"principal|null",after:None},
    Step{id:781,key:"grant_snapshot.party_read_batch",name:"reader_parties",n:2,tags:"reader_parties maker payer order delegation lookup",out:"[direct,lookup,held]",after:Some(780)},
    Step{id:782,key:"grant_snapshot.named_input_path",name:"reader_inputs",n:3,tags:"reader_inputs payer need named input path missing",out:"[id,path|[named,consumer]]*",after:Some(781)},
    Step{id:783,key:"grant_snapshot.live_grant_query_plan",name:"reader_recheck",n:3,tags:"reader_recheck minimal live head retained pin",out:"[pin,live_ids]",after:Some(782)},
    Step{id:784,key:"grant_snapshot.dual_revision_intersection",name:"reader_delta",n:5,tags:"reader_delta retained live revoked future grants",out:"[id,state]*",after:Some(783)},
    Step{id:785,key:"grant_snapshot.revocation_reply_barrier",name:"reader_seal",n:7,tags:"reader_seal revoke reply barrier revision redact",out:"[fresh,visible_slots]",after:Some(784)},
    Step{id:786,key:"grant_snapshot.actor_change_invalidation",name:"reader_reset",n:2,tags:"reader_reset invalidate stale session actor switch",out:"drop_cached_decisions",after:Some(780)},
    Step{id:787,key:"grant_snapshot.order_alias_isolation",name:"reader_slots",n:7,tags:"reader_slots shared body alias protect denied order",out:"first_visible_index|null per slot",after:Some(781)},
    Step{id:788,key:"grant_snapshot.dispute_evidence_bundle",name:"reader_review",n:7,tags:"reader_review dispute history refund judge withheld",out:"[order,review_slot|null]*",after:Some(781)},
    Step{id:789,key:"grant_snapshot.read_effect_ceiling",name:"reader_effects",n:8,tags:"reader_effects read deny write reserve publish",out:"[order,allow_mask,deny_mask]*",after:Some(784)},
];

const FIELDS: [&str; 8] = [
    "pin:[market,session,actor0,generation]",
    "orders:[id,need0,payer,maker,body_key,disputed01]*",
    "pinned:[input,consumer,need,payer,named,resolved]*",
    "head:stamp",
    "live:edges",
    "seal:stamp",
    "wtn_visible:ids",
    "effects:read=1",
];

fn fields(s: &Step) -> Vec<&'static str> {
    if s.id == 786 {
        vec![FIELDS[0], FIELDS[3]]
    } else {
        FIELDS[..s.n].to_vec()
    }
}

pub(crate) fn templates() -> impl Iterator<Item = Value> {
    STEPS.iter().map(|s| {
        let args = fields(s);
        let mut node = vec![json!(s.name)];
        node.extend((0..args.len()).map(|i| json!({"1":[i]})));
        json!([s.name,args,[1,args.len(),[node],[{"0":[0]}]]])
    })
}

pub(crate) fn describe(key: &str) -> Option<[Value; 2]> {
    let s = STEPS.iter().find(|s| s.key == key)?;
    Some([
        json!({"call":"task","args":["run",s.name,fields(s)],"out":s.out,"dispatch":false,"retry":false,"authority":"none"}),
        json!({"scope":"preview","issuer":"WTN","ids":"positive_host_handles","zero":"anonymous_or_no_need","max":LIMIT,"native":"grants::Plan","edge":"single_WTN_resolved_witness_per_input"}),
    ])
}

fn numbers<const N: usize>(v: &Value) -> Option<[u64; N]> {
    let row = v.as_array()?;
    if row.len() != N {
        return None;
    }
    let mut items = [0; N];
    for (item, v) in items.iter_mut().zip(row) {
        *item = v.as_u64()?;
    }
    Some(items)
}
fn vector<T>(v: &Value, f: impl Fn(&Value) -> Option<T>) -> Option<Vec<T>> {
    let a = v.as_array().filter(|a| a.len() <= LIMIT)?;
    a.iter().map(f).collect()
}
fn stamp(v: &Value) -> Option<Stamp> {
    let [market, session, actor, revision] = numbers(v)?;
    let s = Stamp {
        market,
        session,
        actor,
        revision,
    };
    s.known().then_some(s)
}
fn edge(v: &Value) -> Option<ResolvedInput> {
    let [input, consumer, need, payer, named, resolved] = numbers(v)?;
    Some(ResolvedInput {
        input,
        consumer,
        need,
        payer,
        named,
        resolved,
    })
}
fn order(v: &Value) -> Option<Order> {
    let [id, need, payer, maker, body_key, d] = numbers(v)?;
    (d <= 1).then_some(Order {
        id,
        need,
        payer,
        maker,
        body_key,
        disputed: d == 1,
    })
}

pub(crate) fn preview(s: &Step, fields: &[&Value]) -> Option<Value> {
    if fields.len() != s.n {
        return None;
    }
    let at = stamp(fields[0])?;
    if s.id == 780 {
        return Some(json!((at.actor != 0).then_some(at.actor)));
    }
    if s.id == 786 {
        return Some(json!(!at.same_reader(stamp(fields[1])?)));
    }
    let orders = vector(fields[1], order)?;
    let pinned = if s.id == 781 {
        vec![]
    } else {
        vector(fields[2], edge)?
    };
    let plan = Plan::prepare(
        Page {
            at,
            inputs: &pinned,
        },
        &orders,
    )?;
    if s.id == 781 {
        let mut lists: [Vec<u64>; 3] = Default::default();
        for (id, p) in plan.paths() {
            lists[match p {
                Path::Party => 0,
                Path::Anonymous => 2,
                _ => 1,
            }]
            .push(id);
        }
        return Some(json!(lists));
    }
    if s.id == 782 {
        let paths = plan.paths().map(|(id, p)| {
            let reason = match p {
                Path::Anonymous => "anonymous",
                Path::Party => "party",
                Path::Missing => "missing",
                Path::Payer => "payer",
                Path::Maker => "maker",
                Path::Need => "need",
                Path::Source => "source",
                Path::Named(n) => return json!([id, ["named", n]]),
            };
            json!([id, reason])
        });
        return Some(Value::Array(paths.collect()));
    }
    if s.id == 783 {
        return Some(json!([at.revision, plan.recheck().collect::<Vec<_>>()]));
    }
    let head = stamp(fields[3])?;
    let live = vector(fields[4], edge)?;
    let now = if s.id == 784 { head } else { stamp(fields[5])? };
    let visible = if s.id == 784 {
        vec![]
    } else {
        vector(fields[6], Value::as_u64)?
    };
    let mask = if s.id == 789 {
        u32::try_from(fields[7].as_u64()?).ok()?
    } else {
        READ
    };
    let reply = plan.seal(
        Page {
            at: head,
            inputs: &live,
        },
        now,
        &visible,
        mask,
    )?;
    if s.id == 785 {
        return Some(json!([
            reply.fresh,
            reply
                .slots
                .iter()
                .map(|v| v.literal.is_some())
                .collect::<Vec<_>>()
        ]));
    }
    let rows = reply.slots.iter().map(|v| match s.id {
        784 => json!([
            v.order,
            match v.state {
                State::Changed => "changed",
                State::Party => "party",
                State::Both => "both",
                State::Revoked => "revoked",
                State::Future => "future",
                State::Neither => "neither",
            }
        ]),
        787 => json!(v.literal),
        788 => json!([v.order, if v.review { v.literal } else { None }]),
        789 => json!([v.order, v.allowed, v.denied]),
        _ => unreachable!(),
    });
    Some(Value::Array(rows.collect()))
}

pub(crate) fn retained(args: &[Value]) -> Option<Value> {
    let [scope, exposed, budget] = args else {
        return None;
    };
    let [pin, orders, pinned, head, live, seal] = scope.as_array()?.as_slice() else {
        return None;
    };
    let cap = budget.as_u64().filter(|n| (1..=262144).contains(n))? as usize;
    let orders = vector(orders, order)?;
    let mut bodies = BTreeMap::new();
    let mut free = 1usize << 18;
    let shown = exposed.as_array().filter(|a| a.len() <= LIMIT)?;
    for row in shown {
        let [id, text] = row.as_array()?.as_slice() else {
            return None;
        };
        let raw = text.as_str()?;
        free = free.checked_sub(raw.len())?;
        if bodies.insert(id.as_u64()?, raw).is_some() {
            return None;
        }
    }
    let prior = vector(pinned, edge)?;
    let current = vector(live, edge)?;
    let plan = Plan::prepare(
        Page {
            at: stamp(pin)?,
            inputs: &prior,
        },
        &orders,
    )?;
    let reply = plan.seal(
        Page {
            at: stamp(head)?,
            inputs: &current,
        },
        stamp(seal)?,
        &bodies.keys().copied().collect::<Vec<_>>(),
        READ,
    )?;
    let out = if reply.fresh {
        crate::dindex::retained(&reply.slots, &bodies, cap)?
    } else {
        json!({"hold":"stale"})
    };
    Some(json!([64, 108, out, false]))
}

pub(crate) fn run(s: &Step, params: &[&Value]) -> R<Value> {
    let data = preview(s, params).ok_or((27, 0))?;
    Ok(json!({"preview":data,"authority":"none","dispatch":false}))
}
