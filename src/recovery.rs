use crate::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashSet;

mod fence;
mod flights;
mod receipts;
mod schema;
mod tickets;
pub use fence::divergence;
pub use flights::{ReadPlan, reconcile, replay_images};
pub(crate) use schema::{STEPS, describe, templates};
pub use tickets::{TicketRows, TicketTable};

const MAX: usize = 256;
const MAX_COST: u64 = 32_768_000_000_000;

pub(crate) fn wire(frame: &Value) -> crate::R<Value> {
    match frame[0].as_u64() {
        Some(72) => flights::batch(frame),
        Some(73) => reconcile(frame),
        Some(74) => tickets::batch(frame),
        Some(75) => flights::restore::batch(frame),
        _ => Err((27, 0)),
    }
}

fn word(s: &str, limit: usize) -> bool {
    (1..=limit).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b'#' | b'"'))
}

fn pin(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn scope(scope: &Value) -> Option<&str> {
    let [market, actor] = scope.as_array()?.as_slice() else {
        return None;
    };
    let who = actor.as_str()?;
    (pin(market.as_str()?) && word(who, 100)).then_some(who)
}

fn read_quote(actor: &str, q: &Value) -> Option<(Value, Vec<u32>)> {
    if q["payer"] != actor || !q.get("refused")?.is_null() || q["shortfall"] != 0 {
        return None;
    }
    let offers = q["offers"].as_array()?;
    if !(1..=32768).contains(&offers.len()) {
        return None;
    }
    let free = q["spend"]["free"].as_u64()?;
    let mut sum = 0u64;
    let mut seen = HashSet::new();
    let mut ids = Vec::new();
    let mut amounts = Vec::new();
    let mut terms = Sha256::new()
        .chain_update(b"wtn quote v2\n")
        .chain_update(free.to_string());
    for line in offers {
        let line = line.as_str()?;
        if line.is_empty() || line.contains(['\r', '\n', '\0']) {
            return None;
        }
        terms.update(b"\n");
        terms.update(line);
        if line.starts_with('#') {
            continue;
        }
        let mut f = line.split(' ');
        let ("offer", id, payer, n, maker) =
            (f.next()?, f.next()?, f.next()?, f.next()?, f.next()?)
        else {
            return None;
        };
        if ids.len() >= MAX
            || payer != actor
            || !word(id, 500)
            || !seen.insert(id)
            || !word(maker, 100)
            || f.next().is_some_and(|s| !word(s, 500))
            || f.next().is_some()
        {
            return None;
        }
        let amount = n.parse::<u64>().ok()?;
        if !(1..=1_000_000_000).contains(&amount) || n.len() > 10 || n.starts_with(['+', '0']) {
            return None;
        }
        sum = sum.checked_add(amount)?;
        ids.push(id);
        amounts.push(amount as u32);
    }
    if ids.is_empty()
        || q["cost"].as_u64()? != sum
        || q["spend"]["earned"].as_u64()?.checked_add(free)? != sum
    {
        return None;
    }
    let hash = hex::encode(terms.finalize());
    let mut purchase = json!({"v":1,"free":free});
    let expected = if let Some(binding) = q.get("approval") {
        if !pin(binding.as_str()?) {
            return None;
        }
        purchase["v"] = 2.into();
        purchase["approval"] = binding.clone();
        crate::library::hash(&json!(["wtn-route-v1", binding, hash]))
    } else {
        hash
    };
    if q["quote_id"] != expected {
        return None;
    }
    purchase["quote_id"] = expected.into();
    purchase["offers"] = q["offers"].clone();
    let mut args = json!({"ids":ids});
    args["purchase"] = purchase;
    Some((args, amounts))
}

fn earnings(actor: &str, group: bool, ids: &Value, cost: &Value) -> Option<Value> {
    let jobs = ids.as_array()?;
    let mut seen = HashSet::new();
    if !(1..=MAX).contains(&jobs.len())
        || !jobs
            .iter()
            .all(|id| id.as_str().is_some_and(|s| word(s, 500) && seen.insert(s)))
    {
        return None;
    }
    if group {
        let batches = cost.as_array()?;
        if !(2..=jobs.len()).contains(&batches.len()) {
            return None;
        }
        let mut left = jobs.len() as u64;
        for b in batches {
            let n = b["count"].as_u64()?;
            if b.as_object()?.len() != 2 || n == 0 || b["cost"].as_u64()? > MAX_COST {
                return None;
            }
            left = left.checked_sub(n)?;
        }
        if left != 0 {
            return None;
        }
    } else if cost.as_u64()? > MAX_COST {
        return None;
    }
    Some(json!({"who":actor,"ids":ids,"cost":cost,"revision":"latest","summary":true}))
}

#[derive(Clone, Copy)]
enum Kind {
    Purchase,
    Earnings,
}
impl Kind {
    fn read(self) -> &'static str {
        match self {
            Self::Purchase => "receipts",
            Self::Earnings => "earnings",
        }
    }
}

pub struct Review<'a> {
    operation: &'a str,
    kind: Kind,
    seal: String,
    arguments: Value,
    amounts: Vec<u32>,
}

impl<'a> Review<'a> {
    pub fn compile(host: &Value, approved: &'a Value) -> Option<Self> {
        let actor = scope(host)?;
        let (op, tail) = approved.as_array()?.split_first()?;
        let operation = op.as_str()?;
        let (kind, (arguments, amounts)) = match (operation, tail) {
            ("buy", [q]) => (Kind::Purchase, read_quote(actor, q)?),
            ("commit_exact" | "reuse_exact" | "commit_group", [ids, cost]) => (
                Kind::Earnings,
                (
                    earnings(actor, operation == "commit_group", ids, cost)?,
                    Vec::new(),
                ),
            ),
            _ => return None,
        };
        let body = serde_json::to_vec(&("zyme.recovery.1", host, operation, &arguments)).ok()?;
        if body.len() > (1 << 20) - 4096 {
            return None;
        }
        let seal = hex::encode(Sha256::digest(&body));
        Some(Self {
            operation,
            kind,
            seal,
            arguments,
            amounts,
        })
    }

    pub fn ticket(&self) -> Value {
        json!([
            1,
            self.operation,
            self.seal,
            self.arguments["ids"].as_array().unwrap().len()
        ])
    }

    fn bound(&self, saved: &Value) -> bool {
        saved == &self.ticket()
    }

    fn uncertain(operation: &str, observation: &Value) -> bool {
        let Some([op, cut, reply]) = observation.as_array().map(Vec::as_slice) else {
            return false;
        };
        if op != operation
            || !matches!(
                cut.as_str(),
                Some("before_append" | "after_append" | "after_commit" | "unknown")
            )
        {
            return false;
        }
        reply.is_null()
            || (reply.is_object()
                && (reply["outcome"] == "unknown"
                    || matches!(
                        reply["status"].as_str(),
                        Some("revision_uncertain" | "durability_uncertain")
                    )))
    }

    pub fn resume(self, saved: &Value, observation: &Value) -> Option<Value> {
        if !self.bound(saved) || !Self::uncertain(self.operation, observation) {
            return None;
        }
        Some(self.request())
    }

    fn request(self) -> Value {
        let mut read = json!({"name": self.kind.read()});
        read["arguments"] = self.arguments;
        read
    }
}

fn decision(read: Option<Value>) -> Value {
    let mut v = json!({"payment":"unknown","dispatch":false,"retry":false,"read":null});
    if let Some(r) = read {
        v["read"] = r;
    }
    v
}

pub(crate) fn run(op: &str, fields: &[&Value]) -> crate::R<Value> {
    if let ("receipt_rows", [table]) = (op, fields) {
        return receipts::expand(table).ok_or((27, 0));
    }
    let [host, approved, rest @ ..] = fields else {
        return Err((27, 0));
    };
    let review = Review::compile(host, approved);
    match (op, rest) {
        ("replay_fence", [ticket, obs, frames]) => Ok(fence::fence(review, ticket, obs, frames)),
        ("receipt_errors" | "receipt_replay", [ticket, anchor, page, extra]) => {
            let view = receipts::project(review, ticket, anchor, page);
            Ok(if op == "receipt_errors" {
                fence::split(&view[1], extra)
            } else {
                fence::replay(&view[1], ticket, anchor, extra)
            })
        }
        ("receipt_join", [ticket, anchor, page]) => {
            Ok(receipts::project(review, ticket, anchor, page))
        }
        ("save_review", []) => Ok(review.map(|r| r.ticket()).unwrap_or(Value::Null)),
        ("review_bound", [ticket]) => Ok(json!(review.is_some_and(|r| r.bound(ticket)))),
        ("recover_read", [ticket, obs]) => Ok(decision(review.and_then(|r| r.resume(ticket, obs)))),
        ("safe_followups", [ticket, obs, actions]) => {
            let valid = review.and_then(|r| r.resume(ticket, obs));
            let list = actions
                .as_array()
                .filter(|l| l.len() <= MAX)
                .ok_or((27, 4))?;
            Ok(decision(valid.filter(|r| list.contains(r))))
        }
        _ => Err((27, 0)),
    }
}
