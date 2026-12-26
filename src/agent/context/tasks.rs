use super::{Agent, Context, R, Record, Retained, Value, array, json};
use crate::library::hash;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeSet, VecDeque},
    sync::{Arc, OnceLock},
};

mod ops;

fn catalog() -> &'static Value {
    static TABLE: OnceLock<Value> = OnceLock::new();
    TABLE.get_or_init(|| serde_json::from_str(include_str!("tasks/catalog.json")).unwrap())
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
        if let Some(data) = page["data"].as_array()
            && let Some(call) = self.calls.iter_mut().rev().find(|c| c.id == id)
        {
            let end = from + data.len().max(1);
            if let Some(span) = call.delivered.get_mut(from..end) {
                span.fill(true)
            }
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

fn copy_value(value: &Value, budget: &mut usize) -> R<Value> {
    let cost = serde_json::to_vec(value).unwrap().len();
    *budget = budget.checked_sub(cost).ok_or((4, 0))?;
    Ok(value.clone())
}

struct Build<'a> {
    inputs: Vec<&'a Value>,
    results: Vec<Arc<Value>>,
    used_inputs: BTreeSet<usize>,
    used_nodes: BTreeSet<usize>,
    budget: usize,
    pending: Pending,
}

impl Build<'_> {
    fn resolve(&mut self, arg: &Value, to: usize, port: usize, output: bool) -> R<Value> {
        let (kind, fields) = if let Some(r) = reference(arg, "0")? {
            ("node", r)
        } else if !output && let Some(r) = reference(arg, "1")? {
            ("input", r)
        } else if !output {
            return copy_value(arg, &mut self.budget);
        } else {
            return Err((27, to));
        };
        let (first, tail) = fields.split_first().ok_or((27, to))?;
        let index = number(first)?;
        let value = if kind == "node" {
            self.used_nodes.insert(index);
            self.results.get(index).ok_or((36, to))?.as_ref()
        } else {
            self.used_inputs.insert(index);
            *self.inputs.get(index).ok_or((36, to))?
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
        copy_value(value, &mut self.budget)
    }
}

type Answer = (Vec<Value>, Retained, Pending);

impl Context {
    fn template(&self, key: &Value) -> R<Value> {
        if let Some(name) = key.as_str() {
            let row = array(&catalog()["catalog"], 0)?
                .iter()
                .find(|r| r[0] == name)
                .ok_or((36, 0))?;
            return Ok(row[2].clone());
        }
        if key.is_u64() {
            let Retained::Task(spec) = &self.record(key)?.retained else {
                return Err((36, 0));
            };
            return Ok((**spec).clone());
        }
        if !key.is_array() || serde_json::to_vec(key).unwrap().len() > 16384 {
            return Err((27, 1));
        }
        Ok(key.clone())
    }

    fn execute_task(&self, id: u32, key: &Value, params: &Value, scope: &[Value]) -> R<Answer> {
        let spec = self.template(key)?;
        let [version, arity, nodes, roots] = array(&spec, 0)? else {
            return Err((27, 0));
        };
        let args = array(params, 2)?;
        let nodes = array(nodes, 0)?;
        let roots = array(roots, 0)?;
        if version != 1
            || number(arity)? != args.len()
            || args.len() > 16
            || !(1..=24).contains(&nodes.len())
            || !(1..=32).contains(&roots.len())
        {
            return Err((27, 0));
        }
        let mut required = scope.iter();
        for (slot, arg) in args.iter().enumerate() {
            if let Some(fields) = reference(arg, "2")? {
                let Some(grant) = required.next() else {
                    return Err((36, slot));
                };
                if fields.len() < 2 || fields.len() > 14 || grant != &json!([slot, fields]) {
                    return Err((36, slot));
                }
            }
        }
        if required.next().is_some() {
            return Err((36, args.len()));
        }
        let mut b = Build {
            inputs: Vec::new(),
            results: Vec::new(),
            used_inputs: BTreeSet::new(),
            used_nodes: BTreeSet::new(),
            budget: 1 << 20,
            pending: Pending::default(),
        };
        if key.is_u64() {
            b.pending.parents.insert(number(key)? as u32);
        }
        b.pending
            .edges
            .push(json!(["plan", hash(&spec), nodes.len(), roots.len()]));
        for (slot, v) in args.iter().enumerate() {
            let value = if let Some([parent, row, fields @ ..]) = reference(v, "2")? {
                let rec = self.record(parent)?;
                let val = rec.rows.get(number(row)?).ok_or((25, slot))?;
                b.pending.parents.insert(rec.id);
                b.pending
                    .edges
                    .push(json!(["ref", slot, parent, row, fields]));
                path(val, fields)?
            } else if reference(v, "2")?.is_some() {
                return Err((27, slot));
            } else {
                v
            };
            b.pending.edges.push(json!(["arg", slot, hash(value)]));
            b.inputs.push(value);
        }
        for (index, expr) in nodes.iter().enumerate() {
            let (op, fields) = array(expr, index)?.split_first().ok_or((27, index))?;
            if fields.len() > 12 || !(op.is_u64() || op.as_str().is_some_and(|s| s.len() <= 16)) {
                return Err((27, index));
            }
            let mut frame = vec![op.clone()];
            for (port, arg) in fields.iter().enumerate() {
                frame.push(b.resolve(arg, index, port, false)?)
            }
            let frame = Value::Array(frame);
            let key = hash(&frame);
            let hit = b
                .pending
                .novel
                .iter()
                .chain(self.history.cache.iter())
                .find(|m| m.key == key);
            let (value, digest) = if let Some(memo) = hit {
                if memo.owner != id {
                    b.pending.parents.insert(memo.owner);
                }
                b.pending.reused += 1;
                b.pending
                    .edges
                    .push(json!(["reuse", index, memo.owner, memo.node]));
                (memo.value.clone(), memo.digest.clone())
            } else {
                let value = Arc::new(ops::run(frame).map_err(|(c, _)| (c, index))?);
                let encoded = serde_json::to_vec(&*value).unwrap();
                let bytes = encoded.len();
                b.budget = b.budget.checked_sub(bytes).ok_or((4, index))?;
                let digest = hex::encode(Sha256::digest(encoded));
                b.pending.novel.push(Memo {
                    key: key.clone(),
                    value: value.clone(),
                    digest: digest.clone(),
                    bytes,
                    owner: id,
                    node: index,
                });
                (value, digest)
            };
            b.pending.count += 1;
            b.pending
                .edges
                .push(json!(["step", index, op, key, digest]));
            b.results.push(value);
        }
        let mut rows = Vec::new();
        for (slot, root) in roots.iter().enumerate() {
            if let Some([tag, arg]) = root.as_array().map(Vec::as_slice)
                && tag == "spread"
            {
                let values = b.resolve(arg, nodes.len(), slot, true)?;
                let Value::Array(values) = values else {
                    return Err((27, slot));
                };
                rows.extend(values);
            } else {
                rows.push(b.resolve(root, nodes.len(), slot, true)?);
            }
        }
        if b.used_nodes.len() != nodes.len() || b.used_inputs.len() != args.len() {
            return Err((36, nodes.len()));
        }
        Ok((rows, Retained::Task(Box::new(spec)), b.pending))
    }

    pub(super) fn task(&self, q: &Value, id: u32) -> R<Answer> {
        if q.get("ref").is_some() {
            return Err((27, 0));
        }
        let args = if let Some(v) = q.get("args") {
            array(v, 0)?
        } else {
            &[]
        };
        let calls = &self.history.calls;
        let rows = match args {
            [op] if op == "trial" => array(&catalog()["trial"], 0)?.to_vec(),
            [op] if op == "feedback" => calls.iter().filter_map(|c| c.feedback.clone()).collect(),
            [op] if op == "tally" => {
                let choices = array(&catalog()["capabilities"], 0)?;
                let mut counts = vec![0usize; choices.len()];
                let mut total = 0usize;
                let mut none = 0usize;
                for report in calls.iter().filter_map(|c| c.feedback.as_ref()) {
                    if report[3] == 0 {
                        none += 1
                    } else {
                        let slot = choices
                            .iter()
                            .position(|v| v == &report[3])
                            .ok_or((31, 0))?;
                        counts[slot] += 1;
                    }
                    total += 1;
                }
                vec![json!([
                    "session",
                    hash(&json!([catalog()["verdicts"], choices, 0])),
                    total,
                    none,
                    choices,
                    counts
                ])]
            }
            [op, which, rest @ ..] if op == "next" || op == "feedback" => {
                let rec = self.record(which)?;
                let Retained::Task(plan) = &rec.retained else {
                    return Err((36, 0));
                };
                let name = array(&catalog()["catalog"], 0)?
                    .iter()
                    .find(|r| r[2] == **plan)
                    .map(|r| &r[0])
                    .ok_or((36, 0))?;
                let call = calls.iter().find(|c| c.id == rec.id).ok_or((36, 0))?;
                let missing = call.delivered.iter().position(|b| !*b);
                if op == "next" && rest.is_empty() {
                    if let Some(report) = &call.feedback
                        && report[3] == 0
                    {
                        vec![json!(["done", rec.id])]
                    } else if let Some(report) = &call.feedback {
                        vec![json!({"call":"find","args":["show",report[3]]})]
                    } else if let Some(from) = missing {
                        vec![json!({"get":rec.id,"from":from})]
                    } else {
                        vec![json!([
                            "feedback",
                            rec.id,
                            catalog()["verdicts"],
                            catalog()["capabilities"],
                            [0, "none", 2]
                        ])]
                    }
                } else if op == "feedback"
                    && let [verdict, capability] = rest
                {
                    if missing.is_some()
                        || !array(&catalog()["verdicts"], 0)?.contains(verdict)
                        || !(capability.as_u64() == Some(0)
                            || array(&catalog()["capabilities"], 0)?.contains(capability))
                        || super::count(q, "take", 12, 64)? == 0
                    {
                        return Err((36, 0));
                    }
                    let report = json!([
                        if capability == 0 { 2 } else { 1 },
                        name,
                        verdict,
                        capability
                    ]);
                    if let Some(previous) = &call.feedback {
                        if *previous != report {
                            return Err((31, 0));
                        }
                        vec![report]
                    } else {
                        return Ok((
                            vec![report.clone()],
                            Retained::Lookup,
                            Pending {
                                feedback: Some((rec.id, report)),
                                ..Pending::default()
                            },
                        ));
                    }
                } else {
                    return Err((27, 0));
                }
            }
            [op, key, params] if op == "run" => return self.execute_task(id, key, params, &[]),
            [op, key, params, scope] if op == "scoped" => {
                return self.execute_task(id, key, params, array(scope, 3)?);
            }
            [op, key] if op == "needs" => {
                let spec = self.template(key)?;
                let arity = number(&spec[1])?;
                if arity > 16 {
                    return Err((4, 0));
                }
                let names = catalog()["catalog"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|r| r[2] == spec)
                    .map(|r| &r[1]);
                let mut rows = vec![json!(["plan", hash(&spec), arity, "pure"])];
                for slot in 0..arity {
                    let mut ports = vec![];
                    for (i, node) in array(&spec[2], 2)?.iter().enumerate() {
                        for (j, arg) in array(node, i)?.iter().skip(1).enumerate() {
                            if let Some((n, tail)) =
                                reference(arg, "1")?.and_then(|r| r.split_first())
                                && number(n)? == slot
                            {
                                ports.push(json!([i, j, tail]));
                            }
                        }
                    }
                    if ports.is_empty() {
                        return Err((36, slot));
                    }
                    rows.push(json!(["require", slot, names.map(|n| &n[slot]), ports]));
                }
                rows
            }
            [op, key] if op == "show" => vec![self.template(key)?],
            [op, which] if op == "edges" => calls
                .iter()
                .find(|c| which == c.id)
                .ok_or((36, 0))?
                .edges
                .clone(),
            [op, which] if op == "links" => {
                let target = u32::try_from(number(which)?).map_err(|_| (27, 0))?;
                let mut links = vec![];
                for c in calls {
                    for &p in &c.parents {
                        if p == target || c.id == target {
                            links.push(json!([c.id, "uses", p]))
                        }
                    }
                }
                links
            }
            [op] if op == "recent" => calls
                .iter()
                .rev()
                .map(|c| json!([c.id, c.name, c.count, c.reused, c.parents]))
                .collect(),
            [op] if op == "schema" => array(&catalog()["schema"], 0)?.to_vec(),
            [] | [Value::String(_)] if args.is_empty() || args[0] == "catalog" => {
                array(&catalog()["catalog"], 0)?
                    .iter()
                    .map(|row| json!([row[0], row[1], row[2][2].as_array().unwrap().len()]))
                    .collect()
            }
            _ => return Err((27, 0)),
        };
        Ok((rows, Retained::Lookup, Pending::default()))
    }
}
