use crate::{Kernel, Plan, R, Value, compile, json, tranche::Step};
use std::{cell::RefCell, sync::OnceLock};

pub(crate) const STEPS: &[Step] = &[
    Step {
        id: 2160,
        key: "reward.review_revision",
        name: "review_step",
        fields: &[
            "read|reopen|confirm",
            "current:[book,slot,rev]|null",
            "handle:[book,slot,rev]|null",
        ],
        tags: "review_step WTN synthetic reward discovery stale award dispute review revision feedback receipt hold",
        out: "[hold,missing|mismatch|phase]|[inspect|would_reopen|would_confirm,rev] synthetic indices only, no payment",
        after: None,
    },
    Step {
        id: 2161,
        key: "reward.review_program",
        name: "review_ir",
        fields: &["format:1"],
        tags: "review_ir WTN reward review transition compiled pure local batch bytecode",
        out: "u64 projection, zero holds, no evidence validation or authority",
        after: Some(2160),
    },
    Step {
        id: 2162,
        key: "reward.review_batch",
        name: "review_batch",
        fields: &["1..64 [op,book,slot,rev,source,award,seen] u64 rows, op read0 reopen1 confirm2"],
        tags: "review_batch WTN pure synthetic revision decision proof checked projector guarded batch",
        out: "values in input order, 0 hold, else projected revision. No proof of payment or authority",
        after: Some(2161),
    },
];

const WTN: &str = "4ee044bb37d64620ce4a64ebd228492bf772362b";
const PIN: &str = "90515e2ab4bd4fd8591a1923c0a09a821d99346fd8c9b65abeebcf298e05ff18";

#[rustfmt::skip]
pub(crate) const PROGRAM: &[u8] = &[
    10,1,129,35, 10,2,129,35,41, 10,3,129,35,41,
    10,1,10,4,40,41, 10,2,10,5,40,41, 10,3,10,6,40,41,
    10,3,130,39,129,40,
    10,0,128,40, 10,0,129,40, 1,254,255,255,255,255,255,255,255,10,3,35,41,42,41,
    10,3,130,39,128,40, 10,0,130,40,41,42,41,
    4,10,3,45,5,10,0,129,35,41,129,45,32,48,
];

fn plan() -> R<&'static Plan> {
    static PLAN: OnceLock<R<Plan>> = OnceLock::new();
    PLAN.get_or_init(|| compile(PROGRAM))
        .as_ref()
        .map_err(|e| *e)
}

fn batch(value: &Value) -> R<Value> {
    let rows = value.as_array().ok_or((27, 0))?;
    if !(1..=64).contains(&rows.len()) {
        return Err((4, rows.len()));
    }
    let mut args = [[0; 7]; 64];
    for (i, (row, args)) in rows.iter().zip(&mut args).enumerate() {
        let fields = row.as_array().filter(|r| r.len() == 7).ok_or((27, i))?;
        for (field, slot) in fields.iter().zip(args) {
            *slot = field.as_u64().ok_or((27, i))?;
        }
    }
    let mut out = [0; 64];
    let out = &mut out[..rows.len()];
    let mut projector = plan()?.projector()?;
    projector.batch(args[..rows.len()].as_flattened(), out)?;
    Ok(json!({"values":out,"fused":projector.fused(),"retry":false}))
}

fn project(words: &[u64; 7]) -> R<u64> {
    thread_local! {
        static VM: RefCell<R<Kernel<'static>>> = RefCell::new(plan().and_then(Plan::kernel));
    }
    VM.with(|cache| {
        let mut state = cache.try_borrow_mut().map_err(|_| (31, 0))?;
        Ok(state.as_mut().map_err(|e| *e)?.apply(words)?[0])
    })
}

fn stamp(value: &Value) -> R<Option<[u64; 3]>> {
    if value.is_null() {
        return Ok(None);
    }
    let Some([book, slot, revision]) = value.as_array().map(Vec::as_slice) else {
        return Err((27, 0));
    };
    let index = |v: &Value| v.as_u64().filter(|n| *n > 0).ok_or((27, 0));
    Ok(Some([index(book)?, index(slot)?, index(revision)?]))
}

fn step(verb: &Value, current: &Value, presented: &Value) -> R<Value> {
    let (action, label) = match verb.as_str() {
        Some("read") => (0, "inspect"),
        Some("reopen") => (1, "would_reopen"),
        Some("confirm") => (2, "would_confirm"),
        _ => return Err((27, 0)),
    };
    let (a, b) = (stamp(current)?, stamp(presented)?);
    let (Some([book, slot, revision]), Some([source, award, seen])) = (a, b) else {
        let missing: Vec<_> = [("current", a), ("handle", b)]
            .into_iter()
            .filter_map(|(name, row)| row.is_none().then_some(name))
            .collect();
        return Ok(json!(["hold", {"missing":missing}]));
    };
    let next = project(&[action, book, slot, revision, source, award, seen])?;
    if next != 0 {
        return Ok(json!([label, next]));
    }
    let reason = if book != source {
        "book"
    } else if slot != award {
        "slot"
    } else if revision != seen {
        "revision"
    } else if revision == u64::MAX && action == 1 {
        "exhausted"
    } else if revision & 1 == 0 {
        "pending"
    } else {
        "closed"
    };
    Ok(json!(["hold", reason]))
}

pub fn review_ir() -> Value {
    json!({
        "ir":PROGRAM,"inputs":["read0|reopen1|confirm2","book","slot","revision","source","award","seen"],
        "ids":"nonzero synthetic u64, same host only","out":"0 hold, else projected revision",
        "wtn":[WTN,"src/bin/wtn-credit/review_rule.rs",PIN],
        "proof":"proof/ledger/award.smt2","validates":[],"authority":[],"retry":false
    })
}

pub(crate) fn run(op: &str, args: &[&Value]) -> R<Value> {
    match (op, args) {
        ("review_step", [action, current, presented]) => step(action, current, presented),
        ("review_batch", [rows]) => batch(rows),
        ("review_ir", [format]) if format.as_u64() == Some(1) => Ok(review_ir()),
        _ => Err((27, 0)),
    }
}
