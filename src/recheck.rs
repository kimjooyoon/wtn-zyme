use crate::{R, Value, json, tranche::Step};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

mod batch;
mod subject;
mod text;

use subject::{Access, Claim, Decision, Evidence};

const PIN: &str = "[mkt,sid,actor0,rev,env]";
const VERSIONS: &str = "[v,sha256,len,retracted01]*";
const RULES: &str = "[r,proof,env,policy,text?]*";
const TERMS: &str = "[r,(sha256|check)-hex64,env,proved|tested|assumed,text?]*";
const CLAIMS: &str = "[id,paid01,at?,v,[v,r]?,want]*";
const ACCESS: &str = "[pin4,head4,now4,[id,pin,live,seen]*]";
const MEMO: &str = "[key,replay01,scope]*";
const READS: &str = "remaining_reads";
const BUDGET: &str = "[reads,B]";
const BODIES: &str = "[id,hex]*";
const WORK: &str = "[draft,limit]";
const TICKETS: &str = "[id,r,seal]*";

#[rustfmt::skip]
pub(crate) const STEPS: &[Step] = &[
    Step { id:820, key:"evidence_recheck.evidence_subject_lookup", name:"proof_subject", fields:&[PIN,VERSIONS,TERMS,CLAIMS], tags:"proof_subject paid order original origin version retracted", out:"[order,subject|pending,version|reason]*", after:None },
    Step { id:821, key:"evidence_recheck.exact_proof_shortcut", name:"proof_shortcut", fields:&[PIN,VERSIONS,TERMS,CLAIMS], tags:"proof_shortcut identical paid predicate attest no read", out:"[paid_pairs,unresolved_pairs,reads]", after:Some(820) },
    Step { id:822, key:"evidence_recheck.predicate_authority_gate", name:"proof_gate", fields:&[PIN,VERSIONS,TERMS,CLAIMS,ACCESS], tags:"proof_gate order grant visibility hidden alias", out:"[order,want,state,memo_key?]*", after:Some(821) },
    Step { id:823, key:"evidence_recheck.evidence_scope_memo", name:"proof_memo", fields:&[PIN,VERSIONS,TERMS,CLAIMS,ACCESS,MEMO], tags:"proof_memo cached verdict revision reproduced tested failed policy", out:"[order,want,state,miss_key?]*", after:Some(822) },
    Step { id:824, key:"evidence_recheck.evidence_fetch_batch", name:"proof_fetch", fields:&[PIN,VERSIONS,RULES,CLAIMS,ACCESS,MEMO,READS], tags:"proof_fetch group order ids deduplicate 4096 reads", out:"[[order,slots]*,deferred]", after:Some(823) },
    Step { id:825, key:"evidence_recheck.byte_budget_partition", name:"proof_bytes", fields:&[PIN,VERSIONS,RULES,CLAIMS,ACCESS,MEMO,BUDGET], tags:"proof_bytes whole body prefix next budget", out:"[[order,slots]*,deferred,used,next_total?]", after:Some(824) },
    Step { id:826, key:"evidence_recheck.raw_digest_comparison", name:"proof_digest", fields:&[PIN,VERSIONS,RULES,CLAIMS,ACCESS,MEMO,BUDGET,BODIES], tags:"proof_digest raw sha256 binary octets mismatch", out:"[order,want,state]*", after:Some(825) },
    Step { id:827, key:"evidence_recheck.text_rule_admission", name:"proof_text", fields:&[PIN,VERSIONS,RULES,CLAIMS,ACCESS,MEMO,BUDGET,BODIES], tags:"proof_text utf8 check grammar program defer", out:"[order,want,state,rule_count]*", after:Some(825) },
    Step { id:828, key:"evidence_recheck.rule_work_estimate", name:"proof_work", fields:&[PIN,VERSIONS,RULES,CLAIMS,ACCESS,MEMO,BUDGET,BODIES,WORK], tags:"proof_work draft shared rule meter shortfall runnable", out:"[[id,r,state,cost]*,spent,gap,deferred]", after:Some(827) },
    Step { id:829, key:"evidence_recheck.pending_evidence_resume", name:"proof_resume", fields:&[PIN,VERSIONS,RULES,CLAIMS,ACCESS,MEMO,BUDGET,BODIES,WORK,TICKETS], tags:"proof_resume deferred revalidate pin predicate revoke", out:"[rows,spent,gap,held]", after:Some(828) },
];

const MAX_ROWS: usize = 8192;
const MAX_BODY: usize = 4096;
const MAX_READS: usize = 4096;

fn list(value: &Value, limit: usize) -> Option<&[Value]> {
    Some(value.as_array()?.as_slice()).filter(|rows| rows.len() <= limit)
}

fn tuple<const N: usize>(v: &Value) -> Option<&[Value; N]> {
    v.as_array()?.as_slice().try_into().ok()
}

fn number(v: &Value) -> Option<u64> {
    v.as_u64().filter(|n| *n <= 1_000_000_000)
}

fn id(v: &Value) -> Option<u64> {
    number(v).filter(|n| *n != 0)
}

fn bit(v: &Value) -> Option<bool> {
    match v.as_u64()? {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

fn lower_hex(s: &str) -> bool {
    s.bytes()
        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn digest(s: &str) -> Option<&str> {
    (s.len() == 64 && lower_hex(s)).then_some(s)
}

fn sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn preview(op: u16, args: &[&Value]) -> Option<Value> {
    let evidence = Evidence::parse(args)?;
    if op == 820 {
        return Some(Value::Array(
            evidence.claims.iter().map(Claim::subject).collect(),
        ));
    }
    if op == 821 {
        let mut paid = Vec::new();
        let mut unresolved = Vec::new();
        for c in &evidence.claims {
            let pairs = if c.exact() {
                &mut paid
            } else {
                &mut unresolved
            };
            pairs.push([c.order, c.want.id]);
        }
        return Some(json!([paid, unresolved, 0]));
    }
    let access = Access::parse(&evidence, args[4], args.get(5).copied())?;
    let states = evidence.decide(&access, args.get(9).copied())?;
    if op <= 823 {
        let rows = evidence
            .claims
            .iter()
            .zip(&states)
            .map(|(c, state)| json!([c.order, c.want.id, state.label(), state.key()]));
        return Some(Value::Array(rows.collect()));
    }
    batch::plan(op, args, &evidence, states)
}

pub(crate) fn run(name: &str, params: &[&Value]) -> R<Value> {
    STEPS
        .iter()
        .find(|s| s.name == name && s.fields.len() == params.len())
        .and_then(|s| preview(s.id, params))
        .ok_or((27, 0))
}
