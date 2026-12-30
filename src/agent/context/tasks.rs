use super::{Agent, Context, R, Record, Retained, Value, array, json};
use crate::library::hash;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeSet, VecDeque},
    sync::{Arc, OnceLock},
};

pub(super) mod bundle;
mod index;
mod ops;
pub(super) use index::tool_links;
pub(super) fn review_name(name: &str) -> Option<Value> {
    index::named(name).map(|row| index::hit(row, "exact_name"))
}
pub(super) use ops::reuse::{Probe, Snapshot};

fn catalog() -> &'static Value {
    static TABLE: OnceLock<Value> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut value: Value = serde_json::from_str(include_str!("tasks/catalog.json")).unwrap();
        value["catalog"].as_array_mut().unwrap().extend(
            crate::recovery::templates()
                .chain(crate::grants::templates())
                .chain(crate::tranche::templates())
                .chain(crate::book::phase::batch::compact::templates())
                .chain(crate::book::phase::matrix::templates())
                .chain([crate::book::phase::source::template()])
                .chain([crate::book::effects::template()])
                .chain(crate::book::fused::snapshot::templates())
                .chain([crate::book::fused::history::join::template()]),
        );
        value
    })
}

pub(super) fn retained_commit(checked: bool) -> Option<Value> {
    let name = if checked {
        "checked_program"
    } else {
        "program_scope"
    };
    let mut template = catalog()["catalog"]
        .as_array()?
        .iter()
        .find(|row| row[0] == name)?[2]
        .clone();
    if template[2][0][0] != 64 || template[2][0][1] != 79 {
        return None;
    }
    template[2][0][1] = json!(102);
    if checked {
        if template[2][3][0] != 64 || template[2][3][1] != 78 {
            return None;
        }
        template[2][3][1] = json!(101);
    }
    Some(template)
}

fn checked_install(entry: &Value, proof: &Value) -> R<()> {
    let valid_hex = |s: &str, n| {
        s.len() == n
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    };
    let Some(rev) = entry["argv"][5].as_str().filter(|s| valid_hex(s, 40)) else {
        return Err((31, 0));
    };
    let [source, run, attempt] = array(&proof["source"], 0)? else {
        return Err((31, 0));
    };
    let [id, digest, name] = array(&proof["artifact"], 0)? else {
        return Err((31, 0));
    };
    let mut template = entry.clone();
    template["argv"][5] = Value::Null;
    if hash(&template) != "e462754d9dc364cc724aa85778aee1aa0075e1f5dd5738fd23f18be9f6faf0c3"
        || proof["v"] != 1
        || proof["descriptor"] != hash(entry)
        || source != rev
        || [run, attempt, id]
            .iter()
            .any(|v| v.as_u64().is_none_or(|n| n == 0))
        || !["l0", "z0"]
            .iter()
            .any(|job| *name == format!("z5-{job}-{attempt}"))
        || !digest
            .as_str()
            .and_then(|s| s.strip_prefix("sha256:"))
            .is_some_and(|s| valid_hex(s, 64))
        || ["read_set", "transcript"]
            .iter()
            .any(|k| !proof[k].as_str().is_some_and(|s| valid_hex(s, 64)))
        || proof["lf_B"] != json!(Agent::TRIAL_FRAME_BYTES)
        || proof["sessions"] != 780
    {
        return Err((31, 0));
    }
    Ok(())
}

pub(super) fn install_proof() -> R<&'static Value> {
    static PROOF: OnceLock<Option<Value>> = OnceLock::new();
    PROOF
        .get_or_init(|| {
            let proof = serde_json::from_str(include_str!("../../../ci/trial-pin.json")).ok()?;
            checked_install(&catalog()["install"], &proof).ok()?;
            Some(proof)
        })
        .as_ref()
        .ok_or((31, 0))
}

pub(super) fn install() -> R<&'static Value> {
    install_proof()?;
    Ok(&catalog()["install"])
}

#[test]
fn install_requires_one_bounded_source_and_its_separate_receipt() {
    let entry = install().unwrap();
    let proof = install_proof().unwrap();
    for key in proof.as_object().unwrap().keys() {
        let mut changes = proof.clone();
        changes.as_object_mut().unwrap().remove(key);
        assert!(checked_install(entry, &changes).is_err());
    }
    for (pointer, value) in [
        ("/source/0", json!("c".repeat(40))),
        ("/source/1", json!(0)),
        ("/source/2", json!(2)),
        ("/artifact/1", json!("sha256:")),
        ("/artifact/2", json!("z5-z2-1")),
        ("/lf_B/0", json!(4096)),
        ("/sessions", json!(779)),
    ] {
        let mut changes = proof.clone();
        *changes.pointer_mut(pointer).unwrap() = value;
        assert!(checked_install(entry, &changes).is_err());
    }
    for (pointer, value) in [
        ("/argv/5", json!("main")),
        ("/argv/8", json!("wtn-zyme")),
        ("/auto_run", json!(true)),
        ("/network", json!("always")),
    ] {
        let mut changed = entry.clone();
        *changed.pointer_mut(pointer).unwrap() = value;
        let mut forged = proof.clone();
        forged["descriptor"] = json!(hash(&changed));
        forged["source"][0] = changed["argv"][5].clone();
        assert!(checked_install(&changed, &forged).is_err());
    }
}

fn number(v: &Value) -> R<usize> {
    v.as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .ok_or((27, 0))
}

const WINDOW: usize = 64;
const CAP: usize = 131072;

struct Memo {
    key: String,
    digest: String,
    value: Arc<Value>,
    bytes: usize,
    owner: u32,
    node: usize,
}

struct Call {
    id: u32,
    name: String,
    parents: BTreeSet<u32>,
    edges: Vec<Value>,
    count: usize,
    reused: usize,
    delivered: Vec<bool>,
    feedback: Option<Value>,
}

#[derive(Default)]
pub(super) struct History {
    calls: VecDeque<Call>,
    cache: VecDeque<Memo>,
    bytes: usize,
}

#[derive(Default)]
pub(super) struct Pending {
    parents: BTreeSet<u32>,
    edges: Vec<Value>,
    novel: Vec<Memo>,
    count: usize,
    reused: usize,
    feedback: Option<(u32, Value)>,
}

impl History {
    pub(super) fn delivered(&mut self, id: u32, from: usize, page: &Value) {
        if let Some(data) = page["data"].as_array() {
            self.complete(id, from, data.len().max(1));
        }
    }

    pub(super) fn complete(&mut self, id: u32, from: usize, n: usize) {
        if let Some(call) = self.calls.iter_mut().rev().find(|c| c.id == id)
            && let Some(span) = call.delivered.get_mut(from..from + n)
        {
            span.fill(true)
        }
    }

    pub(super) fn publish(&mut self, rec: &Record, q: &Value, encoded: &[u8], mut p: Pending) {
        let Some(name) = q["call"].as_str() else {
            return;
        };
        if let Some((prior, report)) = p.feedback
            && let Some(call) = self.calls.iter_mut().find(|c| c.id == prior)
        {
            call.edges.push(json!(["feedback", rec.id, prior, report]));
            call.feedback = Some(report);
            return;
        }
        if name == "find" || (name == "task" && p.count == 0) {
            return;
        }
        for value in [&q["ref"], &q["args"]["get"]] {
            if let Some(parent) = value.as_u64().and_then(|id| u32::try_from(id).ok()) {
                p.parents.insert(parent);
            }
        }
        let id = rec.id;
        let input = hex::encode(Sha256::digest(
            serde_json::to_vec(&(name, &q["ref"], &q["args"])).unwrap(),
        ));
        let result = hex::encode(Sha256::digest(encoded));
        p.edges
            .insert(0, json!(["call", id, name, input, result, encoded.len()]));
        for parent in &p.parents {
            p.edges.push(json!(["uses", id, parent]));
        }
        for item in p.novel {
            if item.bytes > CAP {
                continue;
            }
            while self.cache.len() >= 32 || self.bytes + item.bytes > CAP {
                self.bytes -= self.cache.pop_front().unwrap().bytes;
            }
            self.bytes += item.bytes;
            self.cache.push_back(item);
        }
        if self.calls.len() == WINDOW {
            self.calls.pop_front();
        }
        self.calls.push_back(Call {
            delivered: if p.count > 0 {
                vec![false; rec.rows.len().max(1)]
            } else {
                vec![]
            },
            feedback: None,
            id,
            name: name.to_owned(),
            parents: p.parents,
            edges: p.edges,
            count: p.count,
            reused: p.reused,
        });
    }
}

fn path<'a>(mut value: &'a Value, keys: &[Value]) -> R<&'a Value> {
    if keys.len() > 12
        || keys
            .iter()
            .any(|k| k.as_str().is_some_and(|s| s.len() > 96))
    {
        return Err((4, 0));
    }
    for key in keys {
        value = if let Some(k) = key.as_str() {
            value.get(k)
        } else {
            value.get(number(key)?)
        }
        .ok_or((25, 0))?;
    }
    Ok(value)
}

fn reference<'a>(v: &'a Value, key: &str) -> R<Option<&'a [Value]>> {
    if v.as_object()
        .is_some_and(|m| m.len() == 1 && m.contains_key(key))
    {
        return Ok(Some(array(&v[key], 0)?));
    }
    Ok(None)
}

#[derive(Clone, Copy)]
struct Ports<'a> {
    inputs: &'a [std::borrow::Cow<'a, Value>],
    results: &'a [Arc<Value>],
}

struct Build {
    used_inputs: BTreeSet<usize>,
    used_nodes: BTreeSet<usize>,
    budget: usize,
    pending: Pending,
}

impl Build {
    fn resolve<'a>(
        &mut self,
        ports: Ports<'a>,
        arg: &'a Value,
        to: usize,
        port: usize,
        output: bool,
    ) -> R<&'a Value> {
        let (kind, fields) = if let Some(r) = reference(arg, "0")? {
            ("node", r)
        } else if !output && let Some(r) = reference(arg, "1")? {
            ("input", r)
        } else if !output {
            return Ok(arg);
        } else {
            return Err((27, to));
        };
        let (first, tail) = fields.split_first().ok_or((27, to))?;
        let index = number(first)?;
        let value = if kind == "node" {
            self.used_nodes.insert(index);
            ports.results.get(index).ok_or((36, to))?.as_ref()
        } else {
            self.used_inputs.insert(index);
            ports.inputs.get(index).ok_or((36, to))?.as_ref()
        };
        let value = path(value, tail)?;
        self.pending.edges.push(json!([
            if output { "out" } else { "in" },
            to,
            port,
            kind,
            index,
            tail
        ]));
        Ok(value)
    }

    fn output(&mut self, ports: Ports<'_>, arg: &Value, slot: usize) -> R<Value> {
        let v = self.resolve(ports, arg, ports.results.len(), slot, true)?;
        let n = serde_json::to_vec(v).unwrap().len();
        self.budget = self.budget.checked_sub(n).ok_or((4, 0))?;
        Ok(v.clone())
    }

    fn bind<'a>(
        &mut self,
        ports: Ports<'a>,
        op: &'a Value,
        fields: &'a [Value],
        scratch: &mut Vec<u8>,
    ) -> R<(Vec<&'a Value>, String)> {
        scratch.clear();
        scratch.push(b'[');
        serde_json::to_writer(&mut *scratch, op).unwrap();
        let mut frame = Vec::with_capacity(1 + fields.len());
        frame.push(op);
        for (port, arg) in fields.iter().enumerate() {
            let value = self.resolve(ports, arg, ports.results.len(), port, false)?;
            scratch.push(b',');
            let start = scratch.len();
            serde_json::to_writer(&mut *scratch, value).unwrap();
            self.budget = self
                .budget
                .checked_sub(scratch.len() - start)
                .ok_or((4, 0))?;
            frame.push(value);
        }
        scratch.push(b']');
        Ok((frame, hex::encode(Sha256::digest(scratch))))
    }
}

type Answer = (Vec<Value>, Retained, Pending);

include!("tasks/execution.rs");
