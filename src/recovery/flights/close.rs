use super::{ReadPlan, bounded};
use crate::{
    R, Value, json,
    recovery::{Review, fence, receipts},
};
use sha2::{Digest, Sha256};

pub fn replay_images(committed: &[u8], first: &[u8], second: &[u8]) -> Value {
    json!([
        hex::encode(Sha256::digest(committed)),
        fence::earliest(committed, first, second)
    ])
}

fn check(binding: &Value, live: &Value, images: &Value) -> R<()> {
    let [expected, diff] = images.as_array().ok_or((27, 5))?.as_slice() else {
        return Err((27, 5));
    };
    if live != binding || expected != &binding[1] || !diff.is_null() {
        return Err((31, 5));
    }
    Ok(())
}

struct Reply<'a> {
    query: &'a Value,
    anchor: &'a Value,
    page: &'a Value,
    extra: &'a Value,
    prior: &'a Value,
}

impl<'a> Reply<'a> {
    fn parse(row: &'a Value) -> R<Self> {
        let [query, anchor, page, extra, prior] = row.as_array().ok_or((27, 6))?.as_slice() else {
            return Err((27, 6));
        };
        Ok(Self {
            query,
            anchor,
            page,
            extra,
            prior,
        })
    }

    fn view(self, host: &Value, source: &Value) -> Option<Value> {
        let ticket = &source[1];
        let review = Review::compile(host, &source[0])?;
        let mut joined = receipts::project(Some(review), ticket, self.anchor, self.page);
        if joined[0].is_null() {
            return None;
        }
        let mut replay = fence::replay(&joined[1], ticket, self.anchor, self.prior);
        if !self.prior.is_null() && replay["record"].is_null() {
            return None;
        }
        let payouts = receipts::expand(&joined[2])?;
        Some(Value::Array(vec![
            joined[0].take(),
            joined[1].take(),
            payouts,
            json!(fence::diagnostics(self.extra)),
            replay["record"].take(),
        ]))
    }
}

pub fn reconcile(frame: &Value) -> R<Value> {
    let [op, binding, reviews, events, live, images, rows] =
        frame.as_array().ok_or((27, 0))?.as_slice()
    else {
        return Err((27, 0));
    };
    if op != 73 {
        return Err((27, 0));
    }
    bounded(frame)?;
    check(binding, live, images)?;
    let plan = ReadPlan::compile(binding, reviews, events)?;
    let replies = rows
        .as_array()
        .filter(|v| v.len() == plan.reads.len())
        .ok_or((31, 6))?
        .iter()
        .map(Reply::parse)
        .collect::<R<Vec<_>>>()?;
    let observed = replies
        .iter()
        .map(|r| (r.query, r.page))
        .collect::<Vec<_>>();
    plan.route(live, &observed).ok_or((31, 6))?;
    let views = replies
        .into_iter()
        .zip(plan.owners)
        .map(|(reply, i)| reply.view(&binding[0], &reviews[i]).unwrap_or(Value::Null))
        .collect::<Vec<_>>();
    let flags = json!({"authority":[],"dispatch":false,"retry":false});
    bounded(&(73, binding, &views, &plan.slots, &flags))?;
    Ok(Value::Array(vec![
        73.into(),
        binding.clone(),
        Value::Array(views),
        json!(plan.slots),
        flags,
    ]))
}

pub(in crate::recovery) fn schema() -> [Value; 2] {
    [
        json!({
            "wire":[73,"binding","reviews","events","live_binding","host_replay","observed"],
            "source":72,"host_replay":["committed_sha256","null|[replay_index0,offset_B]"],
            "host":"replay_images","observed":"[read,host_witness,page,followup,prior_record|null][]",
            "witness":"Review::witness","bytes":[262144,262144],"ordered":true
        }),
        json!({
            "out":[73,"binding","views[]","view_index0_or_null[]",{"authority":[],"dispatch":false,"retry":false}],
            "view":"null|[header,status,[order_id,payout_or_phase][],diagnostics,record|null]",
            "hold":"null|foreign|mixed|diverged|stale|conflict|non_purchase",
            "trust":"host_inputs_only","content":"unchecked","dispatch":false,"retry":false
        }),
    ]
}
