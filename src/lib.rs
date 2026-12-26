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
impl Builder {
    fn node(&mut self, op: Op) -> usize {
        *self.ids.entry(op).or_insert_with(|| {
            self.code.push(op);
            self.code.len() - 1
        })
    }
    fn lit(&mut self, x: u64) {
        let i = self.node(Op(1, x, 0));
        self.stack.push(N(i))
    }
    fn expand(&mut self, src: &[u8], depth: usize, origin: usize) -> R<()> {
        if self.work > 1 << 20 || depth > 32 {
            return Err((4, origin));
        }
        let mut pc = 0;
        while pc < src.len() {
            let at = if depth == 0 { pc } else { origin };
            let op = src[pc];
            pc += 1;
            let mut take = |n: usize| {
                let s = src.get(pc..pc + n).ok_or((1, at))?;
                pc += n;
                Ok(s)
            };
            self.work += 1;
            if self.work > 1 << 20
                || self.code.len() >= LIMIT
                || self.stack.len() >= 4096
                || self.outputs.len() >= 4096
            {
                return Err((4, at));
            }
            macro_rules! pop {
                () => {
                    self.stack.pop().ok_or((2, at))?
                };
                ($t:ident) => {
                    match pop!() {
                        $t(x) => x,
                        _ => return Err((3, at)),
                    }
                };
            }
            match op {
                1 => self.lit(u64::from_le_bytes(take(8)?.try_into().unwrap())),
                2 => {
                    let n = take(1)?[0] as usize;
                    let s = std::str::from_utf8(take(n)?).map_err(|_| (5, at))?;
                    if !symbol(s) {
                        return Err((5, at));
                    }
                    self.stack.push(S(s.into()));
                    self.work += n;
                }
                3 => {
                    let n = u16::from_le_bytes(take(2)?.try_into().unwrap()) as usize;
                    self.stack.push(Q(take(n)?.into()));
                    self.work += n;
                }
                4 => {
                    let a = self.stack.last().ok_or((2, at))?.clone();
                    self.stack.push(a)
                }
                5 => {
                    let b = pop!();
                    let a = pop!();
                    self.stack.extend([b, a])
                }
                6 => {
                    pop!();
                }
                7 => {
                    let q = pop!(Q);
                    self.expand(&q, depth + 1, at)?;
                }
                8 => {
                    let b = pop!(Q);
                    let a = pop!(Q);
                    let n = a.len() + b.len();
                    self.work += n;
                    if n > LIMIT {
                        return Err((4, at));
                    }
                    self.stack.push(Q([&*a, &*b].concat().into()))
                }
                9 => {
                    let q = pop!(Q);
                    let i = pop!(N);
                    let Op(1, n, _) = self.code[i] else {
                        return Err((6, at));
                    };
                    if n > 4096 {
                        return Err((4, at));
                    }
                    for _ in 0..n {
                        self.work += 1;
                        self.expand(&q, depth + 1, at)?;
                    }
                }
                10 => {
                    let slot = take(1)?[0];
                    let i = self.node(Op(10, slot as u64, 0));
                    self.stack.push(N(i));
                }
                11 => {
                    let depth = u16::from_le_bytes(take(2)?.try_into().unwrap()) as usize;
                    let i = self.stack.len().checked_sub(depth + 1).ok_or((2, at))?;
                    self.stack.push(self.stack[i].clone());
                }
                16..=18 => {
                    let line = match op {
                        16 => format!("balance {}", pop!(S)),
                        17 => format!("offers {}", pop!(S)),
                        _ => "phase_totals".into(),
                    };
                    if self.reads.len() >= 4096 && !self.queries.contains_key(&line) {
                        return Err((4, at));
                    }
                    let k = *self.queries.entry(line.clone()).or_insert_with(|| {
                        self.reads.push(line);
                        self.reads.len() - 1
                    });
                    let i = self.node(Op(op, k as u64, 0));
                    self.stack.push(N(i))
                }
                32..=46 => {
                    let [l, r, t] = signature(op).ok_or((0, at))?;
                    let b = if r == 4 { pop!(B) } else { pop!(N) };
                    let a = if l == 4 { pop!(B) } else { pop!(N) };
                    if let (Op(1, x, _), Op(1, y, _)) = (self.code[a], self.code[b])
                        && t == 1
                    {
                        self.lit(calc(op, x, y).ok_or((7, at))?)
                    } else {
                        let i = self.node(Op(op, a as u64, u32::try_from(b).map_err(|_| (4, b))?));
                        self.stack.push(if t == 4 { B(i) } else { N(i) })
                    }
                }
                54 => {
                    let i = pop!(B);
                    self.outputs.push([9, i, 0])
                }
                48 => {
                    let i = pop!(N);
                    self.outputs.push([0, i, 0])
                }
                49 => {
                    let f = pop!(Q);
                    let t = pop!(Q);
                    let i = pop!(B);
                    self.work += t.len() + f.len();
                    if self.work > 1 << 20 {
                        return Err((4, at));
                    }
                    self.outputs.push([1, i, self.pool.len()]);
                    self.pool.extend([t.to_vec(), f.to_vec()]);
                }
                64..=66 => {
                    let policy = if op == 66 {
                        let q = pop!(Q);
                        check_policy(&q, at)?;
                        q.to_vec()
                    } else {
                        vec![]
                    };
                    let i = pop!(N);
                    let who = pop!(S);
                    let name = if op == 65 {
                        pop!(S).as_bytes().to_vec()
                    } else {
                        policy
                    };
                    self.work += who.len() + name.len();
                    self.outputs.push([(op - 60) as usize, i, self.pool.len()]);
                    self.pool.push(who.as_bytes().to_vec());
                    if op != 64 {
                        self.pool.push(name)
                    }
                }
                50..=53 => {
                    let q = pop!(Q);
                    let sink = if op == 53 {
                        [8, pop!(N), self.pool.len()]
                    } else if op == 52 {
                        check_policy(&q, at)?;
                        [7, pop!(N), self.pool.len()]
                    } else if op == 51 {
                        [3, pop!(N), self.pool.len()]
                    } else {
                        [2, 0, self.pool.len()]
                    };
                    self.work += q.len();
                    if self.work > 1 << 20 {
                        return Err((4, at));
                    }
                    self.outputs.push(sink);
                    self.pool.push(q.to_vec())
                }
                128..=255 => self.lit((op - 128) as u64),
                _ => return Err((0, at)),
            }
        }
        Ok(())
    }
}
fn signature(op: u8) -> Option<[u8; 3]> {
    match op {
        32..=34 | 36..=39 | 43 | 44 => Some([1, 1, 1]),
        35 | 40 => Some([1, 1, 4]),
        41 | 42 | 46 => Some([4, 4, 4]),
        45 => Some([4, 1, 1]),
        _ => None,
    }
}
#[inline]
fn calc(op: u8, x: u64, y: u64) -> Option<u64> {
    match op {
        32 => x.checked_add(y),
        33 => x.checked_sub(y),
        34 => x.checked_mul(y),
        35 => Some((x >= y) as u64),
        36 => Some(x.min(y)),
        37 => Some(x.max(y)),
        38 => x.checked_div(y),
        39 => x.checked_rem(y),
        40 => Some((x == y) as u64),
        41 => Some(x & y),
        42 => Some(x | y),
        43 => Some(x.saturating_sub(y)),
        44 => Some(x.abs_diff(y)),
        45 => Some(if x == 1 { y } else { 0 }),
        46 => Some(x ^ y),
        _ => None,
    }
}
pub fn compile(src: &[u8]) -> R<Plan> {
    let mut fuel = 1 << 20;
    build(src, &mut fuel)
}
fn build(src: &[u8], fuel: &mut usize) -> R<Plan> {
    if src.len() > LIMIT {
        return Err((4, LIMIT));
    }
    let mut b = Builder::default();
    b.expand(src, 0, 0)?;
    *fuel = fuel.checked_sub(b.work).ok_or((4, src.len()))?;
    if !b.stack.is_empty() || b.outputs.is_empty() {
        return Err((8, src.len()));
    }
    drop(b.ids);
    drop(b.queries);
    drop(b.stack);
    let mut live = vec![false; b.code.len()];
    for &[tag, id, _] in &b.outputs {
        if tag != 2 {
            live[id] = true
        }
    }
    for (i, &Op(op, a, c)) in b.code.iter().enumerate().rev() {
        if live[i] && op >= 32 {
            live[a as usize] = true;
            live[c as usize] = true;
        }
    }
    let mut remap = vec![0u32; b.code.len()];
    let mut reads = Vec::new();
    let mut code = b.code;
    let mut dst = 0;
    for i in 0..code.len() {
        if !live[i] {
            continue;
        }
        remap[i] = u32::try_from(dst).map_err(|_| (4, i))?;
        let Op(op, a, c) = code[i];
        code[dst] = match op {
            16..=18 => {
                reads.push(std::mem::take(&mut b.reads[a as usize]));
                Op(op, reads.len() as u64 - 1, 0)
            }
            32..=46 => Op(op, remap[a as usize] as u64, remap[c as usize]),
            _ => code[i],
        };
        dst += 1;
    }
    code.truncate(dst);
    if code.capacity() > dst.saturating_add(dst / 4) {
        code.shrink_to_fit()
    }
    drop(live);
    drop(b.reads);
    for [tag, id, _] in &mut b.outputs {
        if *tag != 2 {
            *id = remap[*id] as usize
        }
    }
    drop(remap);
    Ok(Plan {
        checked: (0..b.pool.len()).map(|_| OnceLock::new()).collect(),
        graph: graph::Graph::checked(code, b.outputs, &reads, &b.pool)?,
        reads,
        pool: b.pool,
    })
}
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
pub mod author;
pub mod checks;
mod equivalence;

pub mod book;
mod extension;
pub mod flow;
mod target;
mod trace;
