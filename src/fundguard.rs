use crate::{
    R, Value, json,
    payers::{Index, scan},
    settle::{counted, id, known, list, num, tuple},
    tranche::Step,
};
use std::collections::BTreeSet;
mod request;

#[rustfmt::skip]
pub(crate) const STEPS: &[Step] = &[
    Step { id:1040, key:"fund_eligibility.fund_opportunity_shortlist", name:"fund_shortlist", fields:&["host_maker?","summaries:[id,rev,state,named0?,proof?,target,n,counted]*","minimum"], tags:"fund_shortlist fund net reward work candidates review", out:"ranked:[fund,counted]* skipped:[fund,reason]*", after:None },
    Step { id:1041, key:"fund_eligibility.fund_terms_consensus", name:"fund_consensus", fields:&["fund:[id,rev,state,named0?,proof?,target,n,counted]","members:[id,proof?,target,named0?]*"], tags:"fund_consensus commitment maker terms proof consensus", out:"[common,proof,target,named] or refresh", after:None },
    Step { id:1042, key:"fund_eligibility.fund_action_router", name:"fund_action", fields:&["host_maker?","fund:[id,rev,state,named0?,proof?,target,n,counted]","day","ends","right:[maker?,right]|null"], tags:"fund_action phase boundary existing reservation", out:"review_right|inspect|skip|refresh", after:Some(1040) },
    Step { id:1043, key:"fund_eligibility.maker_request_resolution", name:"fund_request", fields:&["host_maker?","fund","request","prior:[maker?,request,fund,right]*"], tags:"fund_request host maker prior request resolution", out:"[fresh|prior|request_reused|unknown,right?]", after:None },
    Step { id:1044, key:"fund_eligibility.reserved_work_balance", name:"fund_balance", fields:&["host_maker?","fund:[id,rev,state,named0?,proof?,target,n,counted]","right:[maker?,order_ids]","later:[id,phase]*"], tags:"fund_balance reserved work payment expiry frozen award", out:"[frozen_counted,outstanding_ids] or refresh", after:Some(1042) },
    Step { id:1045, key:"fund_eligibility.minimum_top_up_quote", name:"fund_topup", fields:&["target","offers:[id,payer?,phase,earned,free]*"], tags:"fund_topup invert per order fee earned contributions", out:"[counted,shortfall,min_earned?]", after:Some(1041) },
    Step { id:1046, key:"fund_eligibility.maker_detail_gate", name:"fund_gate", fields:&["host_maker?","designated0?","requested_maker?"], tags:"fund_gate host alias detail designation", out:"detail|maker_refused|unknown", after:Some(1042) },
    Step { id:1047, key:"fund_eligibility.independent_maker_options", name:"fund_options", fields:&["fund:[id,rev,state,named0?,proof?,target,n,counted]","pages:[fund,rev,cursor,rows,next0]*","capabilities:[maker?,proof_ids?]*"], tags:"fund_options independent maker proof active payer veto", out:"options:ids blocked:[maker?,reason]*", after:Some(1046) },
    Step { id:1048, key:"fund_eligibility.reservation_blocker_advice", name:"fund_advice", fields:&["host_maker?","request","prior:[maker?,request,fund,right]*","fund:[id,rev,state,named0?,proof?,target,n,counted]","pages:[fund,rev,cursor,rows,next0]*"], tags:"fund_advice priority reservation refusal preflight target veto", out:"code next pin?", after:Some(1043) },
    Step { id:1049, key:"fund_eligibility.reservation_review_packet", name:"fund_packet", fields:&["preflight","host_maker?","request","prior:[maker?,request,fund,right]*","fund:[id,rev,state,named0?,proof?,target,n,counted]","pages:[fund,rev,cursor,rows,next0]*"], tags:"fund_packet pinned terms host inspection no authority", out:"unsigned review or refresh", after:Some(1048) },
];

struct Fund {
    scope: [u64; 2],
    phase: u64,
    designated: Option<u64>,
    proof: Option<u64>,
    target: u64,
    orders: u64,
    total: u64,
}
fn designation(v: &Value) -> Option<Option<u64>> {
    if v.is_null() {
        Some(None)
    } else {
        Some(Some(num(v)?))
    }
}
fn gate(actor: Option<u64>, designated: Option<u64>) -> &'static str {
    match (actor, designated) {
        (Some(_), Some(0)) => "detail",
        (Some(who), Some(named)) if named == who => "detail",
        (Some(_), Some(_)) => "maker_refused",
        _ => "unknown",
    }
}
impl Fund {
    fn load(v: &Value) -> Option<Self> {
        let [fund, rev, phase, named, proof, target, orders, total] = tuple(v)?;
        let data = Self {
            scope: [id(fund)?, id(rev)?],
            phase: num(phase).filter(|s| *s <= 3)?,
            designated: designation(named)?,
            proof: known(proof)?,
            target: id(target)?,
            orders: num(orders)?,
            total: num(total)?,
        };
        if matches!(data.phase, 1 | 3) && (data.orders == 0 || data.total < data.target) {
            return None;
        }
        Some(data)
    }
    fn summary(&self, who: Option<u64>) -> &'static str {
        match self.phase {
            1 | 3 => "fund_reserved",
            2 => "fund_closed",
            _ => match gate(who, self.designated) {
                "detail" if self.proof.is_none() => "unknown",
                "detail" if self.total < self.target => "below_target",
                other => other,
            },
        }
    }
    fn detail(&self, pages: &Value) -> Option<Option<Index>> {
        let detail = scan(self.scope, pages)?;
        let current = detail.next == 0
            && detail.index.active == self.orders
            && detail.index.total == self.total;
        Some(current.then_some(detail.index))
    }
}

fn shortlist(who: &Value, summaries: &Value, floor: &Value) -> Option<Value> {
    let (who, min) = (known(who)?, num(floor)?);
    let (mut ranked, mut skipped) = (vec![], vec![]);
    let mut seen = BTreeSet::new();
    for v in list(summaries, 1, 256)? {
        let f = Fund::load(v)?;
        let fund = f.scope[0];
        if !seen.insert(fund) {
            return None;
        }
        let reason = match f.summary(who) {
            "detail" if f.total < min => "below_minimum",
            "detail" => {
                ranked.push([fund, f.total]);
                continue;
            }
            reason => reason,
        };
        skipped.push((fund, reason));
    }
    ranked.sort_unstable_by_key(|r| (std::cmp::Reverse(r[1]), r[0]));
    Some(json!({"ranked":ranked,"skipped":skipped}))
}

fn consensus(f: Fund, members: &Value) -> Option<Value> {
    let mut same = f.proof.is_some() && f.designated.is_some();
    let mut seen = BTreeSet::new();
    for row in list(members, 1, 1024)? {
        let [key, proof, target, maker] = tuple(row)?;
        if !seen.insert(id(key)?) {
            return None;
        }
        let terms = (known(proof)?, id(target)?, designation(maker)?);
        same &= terms == (f.proof, f.target, f.designated);
    }
    Some(if same && seen.len() as u64 == f.orders {
        json!(["common", f.proof, f.target, f.designated])
    } else {
        json!(["refresh"])
    })
}

fn action(host: &Value, f: Fund, day: &Value, ends: &Value, right: &Value) -> Option<Value> {
    let (actor, open) = (known(host)?, num(day)? < id(ends)?);
    if !right.is_null() {
        let [maker, key] = tuple(right)?;
        let owner = known(maker)?;
        id(key)?;
        return Some(json!(if !matches!(f.phase, 1 | 3)
            || gate(owner, f.designated) != "detail"
            || actor.is_none()
        {
            "refresh"
        } else if owner == actor {
            "review_right"
        } else {
            "skip"
        }));
    }
    Some(json!(if !open || f.phase != 0 {
        "skip"
    } else {
        match f.summary(actor) {
            "detail" => "inspect",
            "unknown" => "refresh",
            _ => "skip",
        }
    }))
}

fn topup(target: &Value, rows: &Value) -> Option<Value> {
    let total = crate::payers::live_total(rows)?;
    let gap = id(target)?.saturating_sub(total);
    let (mut lo, mut hi) = (0u64, 1_000_000_000u64);
    if counted(hi)? < gap {
        return Some(json!([total, gap, null]));
    }
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if counted(mid)? < gap {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    Some(json!([total, gap, lo]))
}

fn options(f: Fund, pages: &Value, capabilities: &Value) -> Option<Value> {
    let index = f.detail(pages)?;
    let (mut allowed, mut blocked) = (vec![], vec![]);
    let mut seen = BTreeSet::new();
    for row in list(capabilities, 1, 256)? {
        let [actor, proofs] = tuple(row)?;
        let maker = known(actor)?;
        if !seen.insert(maker) {
            return None;
        }
        let mut known_proofs = BTreeSet::new();
        if !proofs.is_null() {
            for p in list(proofs, 0, 256)? {
                if !known_proofs.insert(id(p)?) {
                    return None;
                }
            }
        }
        let reason = match (f.summary(maker), maker, index.as_ref()) {
            ("detail", Some(m), Some(idx)) => match idx.maker(m) {
                "active" => "maker_refused",
                "unknown" => "unknown",
                _ if proofs.is_null() => "unknown",
                _ if !known_proofs.contains(&f.proof?) => "proof_missing",
                _ => {
                    allowed.push(m);
                    continue;
                }
            },
            ("detail", _, _) => "refresh",
            (other, _, _) => other,
        };
        blocked.push((maker, reason));
    }
    Some(json!({"options":allowed,"blocked":blocked}))
}
fn preview(name: &str, params: &[&Value]) -> Option<Value> {
    match (name, params) {
        ("fund_shortlist", [who, summaries, min]) => shortlist(who, summaries, min),
        ("fund_consensus", [f, members]) => consensus(Fund::load(f)?, members),
        ("fund_action", [who, f, day, ends, right]) => {
            action(who, Fund::load(f)?, day, ends, right)
        }
        ("fund_request", [who, f, key, prior]) => {
            request::resolve(known(who)?, id(f)?, id(key)?, prior)
        }
        ("fund_balance", [who, f, right, states]) => {
            request::balance(known(who)?, Fund::load(f)?, right, states)
        }
        ("fund_topup", [target, rows]) => topup(target, rows),
        ("fund_gate", [who, named, alias]) => {
            let (host, named, alias) = (known(who)?, designation(named)?, known(alias)?);
            Some(json!(
                if host.is_some() && alias.is_some() && host != alias {
                    "maker_refused"
                } else {
                    gate(host, named)
                }
            ))
        }
        ("fund_options", [f, pages, caps]) => options(Fund::load(f)?, pages, caps),
        ("fund_advice", _) => request::advice(params),
        ("fund_packet", [before, rest @ ..]) => request::packet(before, rest),
        _ => None,
    }
}

pub(crate) fn run(name: &str, params: &[&Value]) -> R<Value> {
    preview(name, params).ok_or((27, 0))
}
