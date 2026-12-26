use super::{Agent, Context, Program, R, Value, array, json};
use crate::{agent::Catalog, library::Bank, session::numbers};

mod capabilities;
pub(super) mod impact;
mod policy;

const JOBS: [&str; 9] = [
    "split_fee",
    "priced_offers",
    "name",
    "price_step",
    "spend",
    "status",
    "opportunities",
    "route",
    "terms",
];
const OPS: [&str; 15] = [
    "add",
    "sub",
    "mul",
    "ge",
    "min",
    "max",
    "div",
    "rem",
    "eq",
    "and",
    "or",
    "shortfall",
    "distance",
    "mask",
    "xor",
];
const FLOW: [&str; 24] = [
    "find",
    "price",
    "quote",
    "ledger",
    "compile",
    "operators",
    "learn",
    "run",
    "check",
    "improve",
    "graph",
    "prove",
    "examples",
    "events",
    "image",
    "restore",
    "focus",
    "compare",
    "cost",
    "pattern",
    "impact",
    "repack",
    "checks",
    "task",
];
const HOST: [&str; 5] = ["issues", "claim_issue", "release_issue", "daemon", "queue"];
const EVENTS: [&str; 8] = [
    "balance", "claim", "deposit", "grant", "withdraw", "offer", "cancel", "pay",
];

use super::Retained;
use crate::daemon::Kind;

include!("calls/describe.rs");
include!("calls/program.rs");
impl Context {
    pub(super) fn dispatch(&self, agent: &Agent, q: &Value, id: u32) -> Output {
        let Some(cmd) = q.get("call") else {
            let needle = match q.get("q") {
                None => String::new(),
                Some(s) => s
                    .as_str()
                    .filter(|x| x.len() <= 64 && x.is_ascii())
                    .ok_or((27, 0))?
                    .to_ascii_lowercase(),
            };
            if let Some(term) = needle.strip_prefix('?') {
                return Ok((
                    capabilities::shorthand(capabilities::Scope::new(agent, self), term)?,
                    Retained::Lookup,
                ));
            }
            if needle == "find" {
                return Ok((vec![describe("find", None)?], Retained::Lookup));
            }
            let active = self
                .cache
                .iter()
                .rev()
                .take(super::SLOTS - 1)
                .find_map(|r| match &r.retained {
                    Retained::Program(program) => Some((r.id, program.as_ref())),
                    _ => None,
                });
            if needle == "restore"
                && let Some(image) = self
                    .cache
                    .iter()
                    .rev()
                    .take(super::SLOTS - 1)
                    .find(|r| matches!(r.retained, Retained::Image))
            {
                return rows(vec![
                    json!({"example":{"call":"restore","args":{"get":image.id}},"out":"program"}),
                ]);
            }
            let mut hits = vec![];
            let host = if agent.work.is_some() {
                HOST.as_slice()
            } else {
                &[]
            };
            let names = FLOW.iter().chain(&JOBS).chain(host);
            if needle.is_empty() {
                return rows(names.map(|v| json!(v)).collect());
            }
            if let Some(name) = names.clone().find(|&&name| name == needle) {
                return rows(vec![describe(name, active)?]);
            }
            for &name in names {
                let entry = describe(name, active)?;
                if name.contains(&needle)
                    || entry.to_string().to_ascii_lowercase().contains(&needle)
                {
                    hits.push(entry)
                }
            }
            for op in operators() {
                if op[0].as_str().unwrap().contains(&needle) {
                    hits.push(json!({"operator":op,"q":"compile"}))
                }
            }
            for name in EVENTS {
                if name.contains(&needle) {
                    hits.push(json!({"event":name,"q":"ledger"}))
                }
            }
            if hits.is_empty() {
                return Ok((capabilities::fallback(&needle)?, Retained::Lookup));
            }
            return rows(hits);
        };
        let name = cmd.as_str().ok_or((27, 0))?;
        if name == "repack" {
            if let Some(id) = q.get("ref") {
                let Retained::Packet(data) = &self.record(id)?.retained else {
                    return Err((36, 0));
                };
                let [at, n] = array(&q["args"], 0)? else {
                    return Err((27, 0));
                };
                let at = at
                    .as_u64()
                    .filter(|n| *n < data.len() as u64)
                    .ok_or((25, 0))? as usize;
                let n = n.as_u64().filter(|n| (1..=512).contains(n)).ok_or((4, 1))? as usize;
                return Ok((
                    vec![json!([
                        at,
                        hex::encode(&data[at..(at + n).min(data.len())])
                    ])],
                    Retained::Lookup,
                ));
            }
            let result = crate::target::pack(array(&q["args"], 0)?)?;
            let wire = serde_json::to_vec(&result[1]).unwrap();
            if wire.len() > 1 << 20 {
                return Err((4, 0));
            }
            return Ok((
                vec![
                    json!([result[1][0], result[2][0], result[2][1]]),
                    result[3].clone(),
                    result[4].clone(),
                ],
                Retained::Packet(wire),
            ));
        }
        if name == "pattern" {
            if let Some(id) = q.get("ref") {
                let Retained::Pattern(p) = &self.record(id)?.retained else {
                    return Err((36, 0));
                };
                let result = p.read(&q["args"], 512)?;
                return Ok((
                    vec![serde_json::to_value(result).map_err(|_| (13, 0))?],
                    Retained::Lookup,
                ));
            }
            let plan = crate::target::Pattern::compile(&q["args"], None)?;
            let summary = plan.summary();
            return Ok((
                vec![json!([summary[1], summary[2]]), summary[3].clone()],
                Retained::Pattern(Box::new(plan)),
            ));
        }
        let program_call = needs_program(name);
        if (!program_call && q.get("ref").is_some())
            || (matches!(
                name,
                "events" | "operators" | "examples" | "graph" | "prove" | "image"
            ) && q.get("args").is_some())
        {
            return Err((27, 0));
        }
        let args = self.args(q)?;
        let args = array(&args, 0)?;
        if args.len() > 4096 {
            return Err((4, args.len()));
        }
        if HOST.contains(&name) {
            let host = agent.work.as_ref().ok_or((28, 0))?;
            if matches!(name, "claim_issue" | "release_issue")
                && (!q["args"].is_array() || q.get("take").is_some_and(|v| v == 0))
            {
                return Err((27, 0));
            }
            return rows(host.invoke(agent, name, args)?);
        }
        if let Some(j) = JOBS.iter().position(|s| *s == name) {
            return packed(agent, j as u8, args);
        }
        match name {
            "checks" => {
                if let [op, rest @ ..] = args
                    && op == "lower"
                    && !rest.is_empty()
                {
                    return rows(crate::checks::purchase::lower(rest)?);
                }
                if let [op, rest @ ..] = args
                    && op == "choose"
                {
                    return rows(crate::checks::choice::choose(rest)?);
                }
                if let [op, subject, reference] = args
                    && op == "relative"
                {
                    return rows(crate::checks::relative(subject, reference)?);
                }
                if let [op, rest @ ..] = args
                    && op == "observed"
                {
                    return rows(crate::checks::observed(rest)?);
                }
                if let [Value::String(k)] = args {
                    let v = crate::checks::schema().get(k).ok_or((27, 0))?;
                    return rows(v.as_array().cloned().unwrap_or_else(|| vec![v.clone()]));
                }
                rows(vec![crate::checks::run(args)?])
            }
            "impact" => Ok((
                impact::query(self.impact.as_deref(), args)?,
                Retained::Lookup,
            )),
            "find" => Ok((
                capabilities::ask(capabilities::Scope::new(agent, self), args)?,
                Retained::Lookup,
            )),
            "cost" => {
                let [now, prev] = args else {
                    return Err((25, args.len()));
                };
                let report = crate::actions::cost::rank(now, prev)?;
                let top: Vec<_> = array(&report[2], 0)?
                    .iter()
                    .map(|v| v[0][1].clone())
                    .collect();
                let mut data = vec![json!(top)];
                data.extend_from_slice(array(&report[1], 0)?);
                rows(data)
            }
            "price" | "quote" => packed(agent, if name == "price" { 67 } else { 68 }, args),
            "ledger" => ledger(args),
            "operators" => rows(operators()),
            "events" => rows(EVENTS.iter().map(|s| json!(s)).collect()),
            "restore" => built(Program::chunks(&agent.session.daemon, args)?, id),
            "compile" => {
                let key = serde_json::to_vec(args).unwrap();
                let plan = agent
                    .session
                    .daemon
                    .build(Kind::Graph, &key, || compile(&agent.bank, args))?;
                built(
                    Program {
                        plan,
                        examples: vec![],
                    },
                    id,
                )
            }
            "learn" => built(learn(agent, args.to_vec())?, id),
            _ => {
                if !FLOW.contains(&name) {
                    return Err((28, 0));
                }
                let recipe = match &self.record(&q["ref"])?.retained {
                    Retained::Program(program) => program.as_ref(),
                    Retained::Feedback(examples) if name == "improve" && args.is_empty() => {
                        return built(learn(agent, examples.clone())?, id);
                    }
                    _ => return Err((36, 0)),
                };
                let p = &recipe.plan;
                if name != "run" {
                    agent.session.daemon.touch(p);
                }
                match name {
                    "compare" => {
                        let [id] = args else {
                            return Err((25, args.len()));
                        };
                        let Retained::Program(other) = &self.record(id)?.retained else {
                            return Err((36, 0));
                        };
                        compare(p, &other.plan)
                    }
                    "prove" => {
                        let wasm = p.wasm()?;
                        let proof = p.obligation(&wasm)?;
                        let answer = crate::extension::solver(&proof)?;
                        if answer != b"unsat\n" {
                            return Err((34, 2));
                        }
                        rows(vec![json!({"dag_eq_wasm":true,"bytes":wasm.len()})])
                    }
                    "examples" => rows(recipe.examples.clone()),
                    "improve" => {
                        if recipe.examples.is_empty() {
                            return Err((30, 0));
                        }
                        let mut examples = recipe.examples.clone();
                        examples.extend_from_slice(args);
                        built(learn(agent, examples)?, id)
                    }
                    "image" => Ok((
                        recipe
                            .image()?
                            .chunks(32)
                            .map(|s| json!(hex::encode(s)))
                            .collect(),
                        Retained::Image,
                    )),
                    "focus" => focus(recipe, args),
                    "graph" => rows(array(&p.graph()[2], 0)?.to_vec()),
                    "run" => {
                        let mut kernel = agent.session.daemon.kernel(p)?;
                        let mut result = Vec::with_capacity(args.len());
                        for (i, x) in args.iter().enumerate() {
                            let input = numbers(x, p.arity()).map_err(|(e, _)| (e, i))?;
                            result.push(json!(kernel.apply(&input).map_err(|(e, _)| (e, i))?));
                        }
                        rows(result)
                    }
                    "check" => {
                        if args.is_empty() {
                            return Err((25, 0));
                        }
                        for (i, row) in args.iter().enumerate() {
                            let [xs, expected] = array(row, i)? else {
                                return Err((25, i));
                            };
                            let numeric = p.graph.roots[0][0] == 0;
                            if (numeric && !expected.is_u64())
                                || (!numeric && !expected.is_boolean())
                            {
                                return Err((3, i));
                            }
                            let got = match p.eval_with(&numbers(xs, p.arity())?, &[]) {
                                Ok(output) => output[0][1].clone(),
                                Err((7, _)) => Value::Null,
                                Err(e) => return Err(e),
                            };
                            if got != *expected {
                                let mut report = json!({"ok":false,"at":i,"got":got});
                                if (1..16).contains(&recipe.examples.len()) {
                                    let mut history = recipe.examples.clone();
                                    history.push(row.clone());
                                    report["next"] = json!({"call":"improve","ref":id});
                                    return Ok((vec![report], Retained::Feedback(history)));
                                }
                                return rows(vec![report]);
                            }
                        }
                        rows(vec![json!({"ok":true,"n":args.len()})])
                    }
                    _ => Err((28, 0)),
                }
            }
        }
    }
}
