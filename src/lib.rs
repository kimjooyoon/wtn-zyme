#[cfg(not(all(
    target_arch = "aarch64",
    any(target_os = "macos", all(target_os = "linux", target_env = "gnu")),
    target_feature = "neon",
    target_endian = "little"
)))]
compile_error!("aarch64:neon:darwin|linux-gnu");

use serde_json::{Value, json};
use std::sync::OnceLock;
use std::{collections::HashMap, rc::Rc};

pub type Fault = (u32, usize);
type R<T> = Result<T, Fault>;
pub const BLOOD_LEAN_REVISION: &str = "acc5fc7e14bc6b2afb22cfb2eb3bfeca07e2e203";
pub const LIMIT: usize = 65535;
#[derive(Clone)]
enum Item {
    N(usize),
    B(usize),
    S(Rc<str>),
    Q(Rc<[u8]>),
}
use Item::*;
#[derive(Hash, Eq, PartialEq, Clone, Copy)]
struct Op(u8, u64, u32);
#[derive(Default)]
struct Builder {
    stack: Vec<Item>,
    code: Vec<Op>,
    ids: HashMap<Op, usize>,
    reads: Vec<String>,
    queries: HashMap<String, usize>,
    outputs: Vec<[usize; 3]>,
    pool: Vec<Vec<u8>>,
    work: usize,
}
mod graph;
fn symbol(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 255
        && !s
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || "#\"'\\ ".contains(c))
}
#[derive(Clone)]
pub struct Plan {
    checked: Vec<OnceLock<usize>>,
    reads: Vec<String>,
    graph: graph::Graph,
    pool: Vec<Vec<u8>>,
}
include!("lib/builder.rs");
impl Plan {
    pub fn reads(&self) -> &[String] {
        &self.reads
    }
    pub fn graph(&self) -> Value {
        self.graph.export(&self.reads, &self.pool)
    }
    pub fn arity(&self) -> usize {
        self.graph.arity
    }
    pub fn effects(&self) -> u8 {
        self.graph.effects()
    }
    pub fn artifact(&self) -> Value {
        json!([
            if self.arity() > 0
                || self.graph.roots.iter().any(|s| s[0] == 9)
                || self.graph.code.iter().any(|op| op.0 > 35)
            {
                4
            } else if self.graph.roots.iter().any(|s| s[0] >= 4) {
                3
            } else if self.graph.roots.iter().any(|s| s[0] == 3) {
                2
            } else {
                1
            },
            self.reads,
            self.graph
                .code
                .iter()
                .map(|&Op(o, a, b)| (o, a, b))
                .collect::<Vec<_>>(),
            self.graph.roots,
            self.pool,
            self.graph()
        ])
    }
    pub fn eval(&self, answers: &[Value]) -> R<Vec<Value>> {
        self.eval_with(&[], answers)
    }
    pub fn eval_with(&self, inputs: &[u64], answers: &[Value]) -> R<Vec<Value>> {
        self.evaluate(inputs, answers).map(|(out, _)| out)
    }
    fn compute(&self, inputs: &[u64], answers: &[Value], regs: &mut Vec<u64>) -> R<()> {
        if inputs.len() != self.arity() {
            return Err((25, inputs.len()));
        }

        if answers.len() != self.reads.len() {
            return Err((9, answers.len()));
        }
        regs.clear();
        for &Op(op, a, b) in &self.graph.code {
            let k = a as usize;
            let x = match op {
                1 => a,
                10 => inputs[k],
                16..=18 => {
                    let v = &answers[k];
                    if v.get("error").is_some() {
                        return Err((10, k));
                    }
                    match op {
                        16 if v["who"].as_str() == self.reads[k].strip_prefix("balance ") => {
                            v["has"].as_u64()
                        }
                        17 => v.as_array().map(|a| a.len() as u64),
                        18 => v["day"].as_u64(),
                        _ => None,
                    }
                    .ok_or((10, k))?
                }
                _ => calc(op, regs[k], regs[b as usize]).ok_or((7, regs.len()))?,
            };
            regs.push(x)
        }
        Ok(())
    }
    fn evaluate(&self, inputs: &[u64], answers: &[Value]) -> R<(Vec<Value>, Vec<u64>)> {
        let mut regs = Vec::with_capacity(self.graph.code.len());
        self.compute(inputs, answers, &mut regs)?;
        Ok((self.finish(&regs)?, regs))
    }
    fn trace(&self, inputs: &[u64], answers: &[Value]) -> Value {
        let mut regs = Vec::with_capacity(self.graph.code.len());
        let result = match self
            .compute(inputs, answers, &mut regs)
            .and_then(|()| self.finish(&regs))
        {
            Ok(out) => json!([1, out]),
            Err((e, i)) => json!([-1, e, i]),
        };
        json!([34, self.graph(), regs, result])
    }
    fn finish(&self, regs: &[u64]) -> R<Vec<Value>> {
        let mut fuel = 1 << 20;
        let out = self
            .graph
            .roots
            .iter()
            .map(|&[tag, i, p]| {
                if tag == 9 {
                    return Ok(json!([5, regs[i] != 0]));
                }
                if tag == 8 {
                    build(&self.pool[p], &mut fuel)?;
                    return Ok(json!([4, regs[i], self.pool[p]]));
                }
                if tag == 7 {
                    let candidate = tune(regs[i], &self.pool[p], &mut fuel)?;
                    return Ok(json!([1, candidate.src]));
                }
                if (4..=6).contains(&tag) {
                    let who = std::str::from_utf8(&self.pool[p]).map_err(|_| (5, p))?;
                    let n = regs[i];
                    return Ok(match tag {
                        4 => json!([3, 64, who, n]),
                        5 => json!([
                            3,
                            65,
                            who,
                            n,
                            std::str::from_utf8(&self.pool[p + 1]).map_err(|_| (5, p))?
                        ]),
                        _ => json!([3, 66, who, n, self.pool[p + 1]]),
                    });
                }
                if tag == 2 {
                    Ok(json!([2, build(&self.pool[p], &mut fuel)?.artifact()]))
                } else if tag == 0 {
                    Ok(json!([0, regs[i]]))
                } else {
                    if tag == 3 {
                        let n = regs[i];
                        let mut next = Vec::with_capacity(9 + self.pool[p].len());
                        if n < 128 {
                            next.push(128 + n as u8)
                        } else {
                            next.push(1);
                            next.extend(n.to_le_bytes());
                        }
                        next.extend_from_slice(&self.pool[p]);
                        build(&next, &mut fuel)?;
                        return Ok(json!([1, next]));
                    }
                    let index = p + usize::from(regs[i] == 0);
                    let next = &self.pool[index];
                    let checked = &self.checked[index];
                    if let Some(cost) = checked.get() {
                        fuel = fuel.checked_sub(*cost).ok_or((4, next.len()))?;
                    } else {
                        let before = fuel;
                        build(next, &mut fuel)?;
                        let _ = checked.set(before - fuel);
                    }
                    Ok(json!([1, next]))
                }
            })
            .collect::<R<Vec<_>>>()?;
        Ok(out)
    }
}
mod kernel;
pub use kernel::Kernel;
pub use kernel::projector::Projector;
pub fn frontier(src: &[u8]) -> R<Value> {
    if src.len() > LIMIT {
        return Err((4, LIMIT));
    }
    let mut b = Builder::default();
    b.expand(src, 0, 0)?;
    let tags: Vec<u8> = b
        .stack
        .iter()
        .map(|x| match x {
            N(_) => 1,
            S(_) => 2,
            Q(_) => 3,
            B(_) => 4,
        })
        .collect();
    let mut ops = vec![1, 2, 3, 10, 18, 128];
    if !tags.is_empty() {
        ops.extend([4, 6, 11]);
    }
    if tags.len() >= 2 {
        ops.push(5);
    }
    if tags.ends_with(&[2]) {
        ops.extend([16, 17]);
    }
    if tags.ends_with(&[1]) {
        ops.push(48);
    }
    if tags.ends_with(&[4]) {
        ops.push(54);
    }
    for op in 32..=46 {
        if let Some([a, b, _]) = signature(op)
            && tags.ends_with(&[a, b])
        {
            ops.push(op)
        }
    }
    if tags.ends_with(&[3]) {
        ops.extend([7, 50]);
    }
    if tags.ends_with(&[1, 3]) {
        ops.extend([51, 52, 53]);
    }
    if tags.ends_with(&[2, 1]) {
        ops.push(64);
    }
    if tags.ends_with(&[2, 2, 1]) {
        ops.push(65);
    }
    if tags.ends_with(&[2, 1, 3]) {
        ops.push(66);
    }
    if tags.ends_with(&[3, 3]) {
        ops.push(8);
    }
    if tags.ends_with(&[4, 3, 3]) {
        ops.push(49);
    }
    if let [.., N(i), Q(_)] = b.stack.as_slice()
        && matches!(b.code[*i], Op(1, 0..=4096, _))
    {
        ops.push(9);
    }
    if src.len() == LIMIT
        || tags.len() >= 4096
        || b.outputs.len() >= 4096
        || b.code.len() >= LIMIT
        || b.work >= 1 << 20
    {
        ops.clear()
    }
    Ok(json!([
        tags,
        ops,
        tags.is_empty() && !b.outputs.is_empty() && b.work <= 1 << 20
    ]))
}

mod daemon;
mod session;
pub use session::Session;

mod tune;
use tune::{check_policy, tune};

pub fn improve(target: u64, policy: &[u8]) -> R<(Vec<u8>, u64, usize)> {
    let c = tune(target, policy, &mut (1 << 20))?;
    Ok((c.src, c.score, c.trials))
}

mod agent;
mod library;
mod link;
pub use agent::Agent;

mod refinement;
mod synthesis;

mod wasm;

mod actions;
pub use actions::span;
pub mod author;
mod award;
pub use award::{Discovery, discovery_ir, review_ir};
mod blood;
pub use blood::{blood_modules, blood_scopes, blood_sources, live as blood_live};
mod casplan;
pub mod checkpoint;
pub mod checks;
mod coalesce;
mod covplan;
mod crash;
pub mod credit;
mod cutover;
mod dindex;
mod equivalence;
mod fair;
mod fdelta;
mod findex;
pub mod floor;
mod fundguard;
mod gatereview;
pub mod grants;
mod isolate;
pub mod origins;
pub use isolate::Epochs;
mod octets;
mod payers;
pub mod preview;
pub mod proof_cover;
mod proofplan;
pub mod readback;
mod recheck;
pub mod recovery;
mod refine;
mod resume;
mod settle;
mod spans;
mod tranche;
mod usage;

pub mod book;
mod extension;
pub mod flow;
mod target;
mod trace;
