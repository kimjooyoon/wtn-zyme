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
    Step {
        id: 2163,
        key: "reward.discovery_program",
        name: "discovery_ir",
        fields: &["format:1"],
        tags: "discovery_ir WTN unmet demand independent approval history duplicate budget pure bytecode",
        out: "synthetic projection on a validated history summary, no authorization",
        after: None,
    },
    Step {
        id: 2164,
        key: "reward.discovery_check",
        name: "discovery_check",
        fields: &[
            "[need,event,author,witness,ticket,first]:u64",
            "1:clear 2:distinct 4:valid 8:gap 16:changed 32:withdrawn 64:disputed",
            "[funder,unit,cap,per_operator,reserve]",
            "0..64 [need,event,author,gross]",
        ],
        tags: "discovery_check WTN private unmet demand zero collateral independent review duplicate cap fee net history",
        out: "hold|prior|limit|would_record gross fee net synthetic only",
        after: Some(2163),
    },
    Step {
        id: 2165,
        key: "reward.evidence_program",
        name: "pair_ir",
        fields: &["format:1"],
        tags: "pair_ir WTN evidence scope exact input issuer origin overlap version rule synthetic bytecode",
        out: "pure comparison only, no trust or credit",
        after: None,
    },
    Step {
        id: 2166,
        key: "reward.evidence_pair",
        name: "discovery_pair",
        fields: &[
            "[finder,funder,publisher]",
            "A:[origin,verifier,need,version,source,input,expect,result]",
            "B:same synthetic u64 0 unknown",
        ],
        tags: "discovery_pair WTN duplicate repost independent verifier publisher operator same input version conflict",
        out: "[scope,origin,roles,missing_offsets] no credit",
        after: Some(2165),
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
        ("pair_ir", [v]) if v.as_u64() == Some(1) => Ok(pair_ir()),
        ("discovery_pair", [roles, a, b]) => compare(roles, a, b),
        ("discovery_ir", [v]) if v.as_u64() == Some(1) => Ok(discovery_ir()),
        ("discovery_check", [ids, flags, budget, history]) => {
            discovery(ids, flags, budget, history)
        }
        ("review_step", [action, current, presented]) => step(action, current, presented),
        ("review_batch", [rows]) => batch(rows),
        ("review_ir", [format]) if format.as_u64() == Some(1) => Ok(review_ir()),
        _ => Err((27, 0)),
    }
}

const DISCOVERY_PIN: &str = "a201636f599df0e773163045834d9b49d8d6e4655117621e98d2a0d878c2d924";

#[rustfmt::skip]
pub(crate) const DISCOVERY: &[u8] = &[
    10,0,129,35, 10,1,129,35,41, 10,2,129,35,41, 10,3,129,35,41, 10,7,129,35,41,
    10,2,10,3,44,129,35,41, 10,2,10,7,44,129,35,41, 10,3,10,7,44,129,35,41,
    10,4,129,35,41, 10,4,10,5,40,41, 10,6,159,40,41,
    10,8,130,35,41, 1,0,202,154,59,0,0,0,0,10,8,35,41,
    10,12,128,40,
    191,10,13,35, 10,9,10,11,36,10,14,43,10,8,35,41,
    10,10,10,15,43,129,35,41, 129,45,129,32,45,129,32,45,
    4,48,131,40,10,8,45,4,48,4,147,32,148,38,4,48,33,48,
];

pub fn discovery_ir() -> Value {
    json!({
        "ir":DISCOVERY,
        "input":["need","event","author","witness","ticket","first","flags","funder","unit","cap","per_operator","reserve"],
        "derived":["prior_by_need_or_event","rows","spent","author_count"],
        "flags":["cleared","distinct","valid","gap","changed","withdrawn","disputed"],
        "result":["hold0|prior1|limit2|would_record3","gross","fee","net"],
        "wtn":[WTN,"src/bin/wtn-credit/discovery_policy.rs",DISCOVERY_PIN],
        "proof":"proof/ledger/discovery.smt2","scope":"synthetic","validates":[],"authority":[],"retry":false
    })
}

mod project;

#[rustfmt::skip]
pub(crate) const PAIR: &[u8] = &[
    10,5,129,35,10,6,129,35,41,10,7,129,35,41,10,8,129,35,41,10,9,129,35,41,
    10,10,129,35,41,10,13,129,35,41,10,14,129,35,41,10,15,129,35,41,10,16,129,35,
    41,10,17,129,35,41,10,18,129,35,41,10,5,10,13,40,10,6,10,14,40,41,10,7,
    10,15,40,41,10,8,10,16,40,41,10,9,10,17,40,41,10,10,10,18,40,129,45,129,
    32,45,129,32,45,48,10,3,129,35,10,11,129,35,41,10,3,10,11,44,129,35,129,45,
    129,32,45,48,10,4,10,12,40,10,4,129,35,41,10,4,10,0,40,10,4,129,35,41,
    42,10,4,10,1,40,10,4,129,35,41,42,10,4,10,2,40,10,4,129,35,41,42,10,
    12,10,0,40,10,12,129,35,41,42,10,12,10,1,40,10,12,129,35,41,42,10,12,10,
    2,40,10,12,129,35,41,42,4,129,45,5,129,45,128,40,10,0,129,35,10,1,129,35,
    41,10,2,129,35,41,10,4,129,35,41,10,12,129,35,41,130,45,45,32,48,
];

pub struct Discovery {
    ids: [[u64; 2]; 64],
    authors: [u64; 64],
    len: usize,
    spent: u64,
}

impl Discovery {
    pub fn prepare(history: &[[u64; 4]]) -> R<Self> {
        if history.len() > 64 {
            return Err((4, history.len()));
        }
        let mut ids = [[0; 2]; 64];
        let mut authors = [0; 64];
        let mut spent = 0u64;
        for (i, &[need, event, author, gross]) in history.iter().enumerate() {
            if need == 0
                || event == 0
                || author == 0
                || ids[..i].iter().any(|v| v[0] == need || v[1] == event)
            {
                return Err((27, i));
            }
            spent = spent.checked_add(gross).ok_or((7, i))?;
            ids[i] = [need, event];
            authors[i] = author;
        }
        Ok(Self {
            ids,
            authors,
            len: history.len(),
            spent,
        })
    }

    #[inline]
    fn bind(&self, input: [u64; 12]) -> R<[u64; 16]> {
        if input[6] > 127 {
            return Err((27, 6));
        }
        let mut row = [0u64; 16];
        row[..12].copy_from_slice(&input);
        row[13] = self.len as u64;
        row[14] = self.spent;
        let seen = |&[need, event]: &[u64; 2]| u64::from((need == input[0]) | (event == input[1]));
        if self.len == self.ids.len() {
            row[12] = self.ids.iter().fold(0, |hit, pair| hit | seen(pair));
        } else {
            for (pair, &author) in self.ids[..self.len].iter().zip(&self.authors) {
                row[12] |= seen(pair);
                row[15] += u64::from(author == input[2]);
            }
        }
        Ok(row)
    }

    #[inline]
    pub fn check(&self, input: [u64; 12]) -> R<[u64; 4]> {
        project::project(&self.bind(input)?).ok_or((7, 0))
    }

    pub fn interpreted(history: &[[u64; 4]]) -> R<impl FnMut([u64; 12]) -> R<[u64; 4]> + 'static> {
        let prepared = Self::prepare(history)?;
        static PLAN: OnceLock<R<Plan>> = OnceLock::new();
        let mut kernel = PLAN
            .get_or_init(|| compile(DISCOVERY))
            .as_ref()
            .map_err(|e| *e)?
            .kernel()?;
        Ok(move |input| {
            kernel
                .apply(&prepared.bind(input)?)?
                .try_into()
                .map_err(|_| (31, 0))
        })
    }
}

fn read(row: &Value, out: &mut [u64], at: usize) -> R<()> {
    let fields = row
        .as_array()
        .filter(|v| v.len() == out.len())
        .ok_or((27, at))?;
    for (v, slot) in fields.iter().zip(out) {
        *slot = v.as_u64().ok_or((27, at))?;
    }
    Ok(())
}
fn pair_ir() -> Value {
    json!({"ir":PAIR,"input":["finder","funder","publisher","A","B"],
    "report":["origin","verifier","need","version","source","input","expect","result"],
    "id":"synthetic host-local u64, 0 unknown, host-resolved operators",
    "input_key":"exact including field presence","origin":"original report, retained across reposts",
    "result":[SCOPE,ORIGIN,ROLES],"missing":"zero-based flattened input offsets",
    "scope":"comparison_only","proof":"proof/ledger/evidence_pair.smt2","validates":[],"authority":[],"retry":false})
}

const SCOPE: [&str; 4] = ["partial", "apart", "disputed", "agree"];
const ORIGIN: [&str; 3] = ["unknown", "same", "different"];
const ROLES: [&str; 3] = ["unknown", "overlap", "unproven"];

fn compare(roles: &Value, a: &Value, b: &Value) -> R<Value> {
    let mut x = [0; 19];
    read(roles, &mut x[..3], 0)?;
    read(a, &mut x[3..11], 1)?;
    read(b, &mut x[11..], 2)?;
    let [s, o, r] = project::pair(&x).ok_or((7, 0))?;
    let mut missing = [0u8; 19];
    let mut n = 0;
    for (i, &k) in x.iter().enumerate() {
        if k == 0 {
            missing[n] = i as u8;
            n += 1;
        }
    }
    Ok(json!([
        SCOPE.get(s as usize).ok_or((31, 0))?,
        ORIGIN.get(o as usize).ok_or((31, 1))?,
        ROLES.get(r as usize).ok_or((31, 2))?,
        &missing[..n]
    ]))
}

fn discovery(ids: &Value, flags: &Value, budget: &Value, history: &Value) -> R<Value> {
    let mut input = [0; 12];
    read(ids, &mut input[..6], 0)?;
    input[6] = flags.as_u64().ok_or((27, 1))?;
    read(budget, &mut input[7..], 2)?;
    let rows = history.as_array().ok_or((27, 3))?;
    if rows.len() > 64 {
        return Err((4, rows.len()));
    }
    let mut prior = [[0; 4]; 64];
    for (i, (row, out)) in rows.iter().zip(&mut prior).enumerate() {
        read(row, out, i)?;
    }
    let [code, gross, fee, net] = Discovery::prepare(&prior[..rows.len()])?.check(input)?;
    let name = ["hold", "prior", "limit", "would_record"]
        .get(code as usize)
        .ok_or((31, 0))?;
    Ok(json!({"decision":name,"gross":gross,"fee":fee,"net":net,"scope":"synthetic","retry":false}))
}
