use crate::{R, Value, json, library::hash, tranche::Step};
use std::collections::{BTreeMap, BTreeSet};

mod continuation;
pub(crate) use continuation::Branch;

const GRAPH: &str = "[goal,root,[[pure|read|effect,parents]]]";
const TRACE: &str = "[node,issued|committed|verified]*";
const SAVED: &str = "[intent,host,policy,artifact,until]";
const NOW: &str = "[intent,host,policy,artifact,now]";
const ACTIONS: &str = "[intent,[[sha256,pure|read|effect,read_id_or_0]...]]";
const DENIALS: &str = "[intent,[[sha256,failed|unsupported|uncertain]...]]";
const GRANTS: &str = "read_ids";

#[rustfmt::skip]
pub(crate) const STEPS:&[Step]=&[
    Step{id:860,key:"feedback_resume.checkpoint_cut",name:"resume_cut",fields:&[GRAPH,TRACE],tags:"resume_cut checkpoint restart reconcile no retry",out:"[done|hold|verify|next,node]",after:None},
    Step{id:861,key:"feedback_resume.intent_fingerprint",name:"resume_intent",fields:&[GRAPH,"subject_sha256","[port,sha256]*"],tags:"resume_intent identity subject immutable binding",out:"intent_sha256",after:Some(860)},
    Step{id:862,key:"feedback_resume.evidence_refresh",name:"resume_fresh",fields:&[SAVED,NOW],tags:"resume_fresh policy digest expiry host",out:"valid|intent|host|policy|artifact|expired",after:Some(860)},
    Step{id:863,key:"feedback_resume.reopen_scope",name:"resume_reads",fields:&[SAVED,NOW,"saved:[op,id]*","live:[op,id]*"],tags:"resume_reads grants reopen read intersection",out:"[reason,read_ids]",after:Some(862)},
    Step{id:864,key:"feedback_resume.missing_only",name:"resume_need",fields:&[GRAPH,TRACE,"max_preview_envelope_B<=4096"],tags:"resume_need missing minimal immediate inputs budget",out:"[state,node,verified_parents]",after:Some(860)},
    Step{id:865,key:"feedback_resume.failure_branch",name:"resume_branch",fields:&[ACTIONS,DENIALS,GRANTS],tags:"resume_branch denial history novel permitted alternative",out:"[next|hold|stop,sha256|null]",after:Some(861)},
    Step{id:866,key:"feedback_resume.claim_transfer",name:"resume_transfer",fields:&["[graph,subject_sha256,bindings]","old:[intent,worker,epoch,until]","live:[intent,worker,epoch,since,until]","[worker,epoch,now]","[intent,epoch,trace]"],tags:"resume_transfer lease expiry successor fence progress",out:"[next|hold|verify|done|fenced,node|null]",after:Some(861)},
    Step{id:867,key:"feedback_resume.patch_rebase",name:"resume_rebase",fields:&[SAVED,NOW,"live:[sha256,parents]*","edits:[node,before,after,[[parent,sha256]...]]*"],tags:"resume_rebase graph patch interrupted dependency preconditions",out:"[reason,remaining_nodes,stale_nodes]",after:Some(862)},
    Step{id:868,key:"feedback_resume.handoff_capsule",name:"resume_handoff",fields:&[SAVED,NOW,"saved:[op,id]*","recipient:[op,id]*","[id,share|secret,sha256]*<=32"],tags:"resume_handoff redacted checkpoint recipient scope",out:"[reason,[[read_id,sha256]...]]",after:Some(863)},
    Step{id:869,key:"feedback_resume.stop_witness",name:"resume_stop",fields:&[ACTIONS,DENIALS,GRANTS],tags:"resume_stop denied remaining missing read authority witness",out:"[available|hold|need_read|exhausted,sha256|read_id|null]",after:Some(865)},
];

const LIMIT: usize = 256;
fn list(v: &Value) -> Option<&[Value]> {
    v.as_array().map(Vec::as_slice).filter(|a| a.len() <= LIMIT)
}
fn word(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| {
        (1..=96).contains(&s.len())
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_-#.".contains(&c))
    })
}
fn digest(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| {
        s.len() == 64
            && s.bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    })
}
fn node(v: &Value) -> Option<usize> {
    let i = usize::try_from(v.as_u64()?).ok()?;
    (i < LIMIT).then_some(i)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Change {
    Missing,
    Issued,
    Committed,
    Verified,
}
struct Node {
    effect: bool,
    parents: Vec<usize>,
    state: Change,
}
struct Graph {
    root: usize,
    nodes: Vec<Node>,
}

impl Graph {
    fn load(v: &Value) -> Option<Self> {
        let [goal, root, graph] = list(v)? else {
            return None;
        };
        word(goal)?;
        let root = node(root)?;
        let mut nodes = vec![];
        let mut count = 0;
        for (i, row) in list(graph)?.iter().enumerate() {
            let [kind, deps] = list(row)? else {
                return None;
            };
            if !matches!(kind.as_str()?, "read" | "pure" | "effect") {
                return None;
            }
            let mut parents = Vec::new();
            for dep in list(deps)? {
                let d = node(dep)?;
                count += 1;
                if d >= i || parents.contains(&d) || count > 1024 {
                    return None;
                }
                parents.push(d);
            }
            nodes.push(Node {
                effect: kind == "effect",
                parents,
                state: Change::Missing,
            });
        }
        (root < nodes.len()).then_some(Self { root, nodes })
    }

    fn observe(&mut self, trace: &Value) -> Option<()> {
        use Change::*;
        let events = trace.as_array().filter(|v| v.len() <= LIMIT * 3)?;
        for e in events {
            let [id, status] = list(e)? else {
                return None;
            };
            let id = node(id)?;
            let v = self.nodes.get(id)?;
            if v.parents.iter().any(|&k| self.nodes[k].state != Verified) {
                return None;
            }
            self.nodes[id].state = match (v.state, v.effect, status.as_str()?) {
                (Missing, true, "issued") => Issued,
                (Issued, true, "committed") => Committed,
                (Missing, false, "verified") | (Committed, true, "verified") => Verified,
                _ => return None,
            };
        }
        Some(())
    }

    fn cut(&self) -> (&'static str, usize) {
        use Change::*;
        for (state, reason) in [(Issued, "hold"), (Committed, "verify")] {
            if let Some(i) = self.nodes.iter().position(|v| v.state == state) {
                return (reason, i);
            }
        }
        let mut i = self.root;
        if self.nodes[i].state == Verified {
            return ("done", i);
        }
        while let Some(&d) = self.nodes[i]
            .parents
            .iter()
            .find(|&&k| self.nodes[k].state != Verified)
        {
            i = d;
        }
        (if self.nodes[i].effect { "hold" } else { "next" }, i)
    }
}

fn fingerprint(graph: &Value, subject: &Value, inputs: &Value) -> Option<Value> {
    Graph::load(graph)?;
    digest(subject)?;
    let mut sorted = BTreeMap::new();
    for row in list(inputs)? {
        let [key, value] = list(row)? else {
            return None;
        };
        if sorted.insert(word(key)?, digest(value)?).is_some() {
            return None;
        }
    }
    Some(json!(hash(&json!([
        "zyme.resume",
        1,
        graph,
        subject,
        sorted
    ]))))
}

fn refresh(saved: &Value, live: &Value) -> Option<&'static str> {
    let a = list(saved)?;
    let b = list(live)?;
    if a.len() != 5 || b.len() != 5 {
        return None;
    }
    let mut reason = None;
    for (i, k) in ["intent", "host", "policy", "artifact"]
        .into_iter()
        .enumerate()
    {
        if digest(&a[i])? != digest(&b[i])? && reason.is_none() {
            reason = Some(k);
        }
    }
    Some(reason.unwrap_or(if a[4].as_u64()? <= b[4].as_u64()? {
        "expired"
    } else {
        "valid"
    }))
}

fn reads(v: &Value) -> Option<BTreeSet<u64>> {
    let mut ids = BTreeSet::new();
    for row in list(v)? {
        let [op, id] = list(row)? else {
            return None;
        };
        let id = id.as_u64().filter(|&n| n > 0)?;
        if word(op)? == "read" {
            ids.insert(id);
        }
    }
    Some(ids)
}

fn read_scope(
    saved: &Value,
    live: &Value,
    prior: &Value,
    now: &Value,
) -> Option<(&'static str, BTreeSet<u64>)> {
    let reason = refresh(saved, live)?;
    let a = reads(prior)?;
    let b = reads(now)?;
    let ids = if reason == "valid" {
        a.intersection(&b).copied().collect()
    } else {
        BTreeSet::new()
    };
    Some((reason, ids))
}

fn decide(name: &str, args: &[&Value]) -> Option<Value> {
    match (name, args) {
        ("resume_intent", [graph, subject, inputs]) => fingerprint(graph, subject, inputs),
        ("resume_fresh", [saved, live]) => Some(json!(refresh(saved, live)?)),
        ("resume_reads", [saved, live, prior, now]) => {
            let (reason, ids) = read_scope(saved, live, prior, now)?;
            Some(json!([reason, ids]))
        }
        ("resume_cut" | "resume_need", [graph, trace, ..]) => {
            let mut graph = Graph::load(graph)?;
            graph.observe(trace)?;
            let (status, i) = graph.cut();
            if name == "resume_cut" {
                return Some(json!([status, i]));
            }
            let parents: &[usize] = if status == "next" {
                &graph.nodes[i].parents
            } else {
                &[]
            };
            Some(json!([status, i, parents]))
        }
        _ => continuation::decide(name, args),
    }
}

pub(crate) fn run(name: &str, args: &[&Value]) -> R<Value> {
    let result = decide(name, args).ok_or((27, 0))?;
    if name == "resume_need" {
        let limit = args
            .get(2)
            .and_then(|a| a.as_u64())
            .filter(|&n| n <= 4096)
            .ok_or((27, 2))?;
        let bytes = serde_json::to_vec(&crate::tranche::envelope(&result))
            .unwrap()
            .len();
        if bytes as u64 > limit {
            return Err((4, bytes));
        }
    }
    Ok(result)
}
