use crate::{
    Plan, R, compile,
    daemon::{Daemon, Kind},
    frontier,
};
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Default)]
pub struct Session {
    epoch: u64,
    registers: Option<Vec<u64>>,
    users: Option<Vec<Vec<usize>>>,
    plan: Option<Arc<Plan>>,
    pub(crate) daemon: Daemon,
    children: Vec<Option<Vec<u8>>>,
}

pub(super) fn bytes(v: &Value) -> R<Vec<u8>> {
    let a = v.as_array().ok_or((13, 0))?;
    if a.len() > crate::LIMIT {
        return Err((4, crate::LIMIT));
    }
    a.iter()
        .enumerate()
        .map(|(i, x)| x.as_u64().and_then(|n| u8::try_from(n).ok()).ok_or((13, i)))
        .collect()
}
impl Session {
    pub(super) fn load(&mut self, src: &[u8]) -> R<Value> {
        let plan = self.daemon.build(Kind::Source, src, || compile(src))?;
        self.epoch = self.epoch.checked_add(1).ok_or((4, 0))?;
        self.children.clear();
        self.registers = None;
        self.users = None;
        let mut result = json!([0, self.epoch, plan.reads()]);
        if plan.arity() > 0 {
            result.as_array_mut().unwrap().push(plan.arity().into());
        }
        self.plan = Some(plan);
        Ok(result)
    }
    pub fn request(&mut self, frame: &Value) -> R<Value> {
        let args = frame.as_array().ok_or((12, 0))?;
        match args.as_slice() {
            [op, src] if op == 0 => self.load(&bytes(src)?),
            [op, src] if op == 26 => {
                let plan = compile(&bytes(src)?)?;
                let wasm = plan.wasm()?;
                if wasm.len() > 1 << 20 {
                    return Err((4, wasm.len()));
                }
                Ok(json!([
                    26,
                    wasm,
                    plan.arity(),
                    plan.reads(),
                    plan.graph
                        .roots
                        .iter()
                        .map(|r| if r[0] == 9 { 4 } else { 1 })
                        .collect::<Vec<_>>()
                ]))
            }
            [op, src] if op == 12 => Ok(json!([12, compile(&bytes(src)?)?.artifact()])),
            [op, src] if op == 4 => Ok(json!([4, compile(&bytes(src)?)?.graph()])),
            [op, src] if op == 3 => Ok(json!([3, frontier(&bytes(src)?)?])),
            [op, epoch, rows] if op == 9 => {
                if epoch.as_u64() != Some(self.epoch) {
                    return Err((14, 0));
                }
                let p = self.plan.as_ref().ok_or((14, 0))?;
                let mut k = self.daemon.kernel(p)?;
                let rows = rows.as_array().ok_or((25, 0))?;
                if rows.len().saturating_mul(p.graph.code.len() + k.width()) > 1 << 20
                    || rows.len() > 65536
                    || rows.len() * k.width() > 262144
                {
                    return Err((4, rows.len()));
                }
                let mut out = Vec::with_capacity(rows.len());
                let n = p.arity();
                let m = k.width();
                let mut args = Vec::with_capacity(n * rows.len().min(64));
                let mut values = vec![0; m * rows.len().min(64)];
                for (block, group) in rows.chunks(64).enumerate() {
                    args.clear();
                    let base = block * 64;
                    let mut valid = 0;
                    for row in group {
                        let Some(a) = row.as_array().filter(|a| a.len() == n) else {
                            break;
                        };
                        args.extend(a.iter().filter_map(Value::as_u64));
                        if args.len() != (valid + 1) * n {
                            break;
                        }
                        valid += 1;
                    }
                    if valid > 0 {
                        if n == 0 {
                            let result = json!(k.apply(&[]).map_err(|(e, _)| (e, base))?);
                            out.resize(out.len() + valid, result);
                        } else {
                            k.batch(&args[..valid * n], &mut values[..valid * m])
                                .map_err(|(e, j)| (e, base + j))?;
                            out.extend(values[..valid * m].chunks_exact(m).map(|row| json!(row)));
                        }
                    }
                    if valid != group.len() {
                        return Err((25, base + valid));
                    }
                }
                Ok(Value::Array(vec![
                    9.into(),
                    self.epoch.into(),
                    Value::Array(out),
                ]))
            }
            [op, epoch, id] if op == 5 => self.change(epoch, id, None),
            [op, epoch, id, value, budget] if op == 6 => {
                self.change(epoch, id, Some((value, budget)))
            }
            [op, epoch] if op == 7 && epoch.as_u64() == Some(self.epoch) => Ok(json!([
                7,
                self.epoch,
                self.plan.as_ref().ok_or((14, 0))?.graph()
            ])),
            [op, _] if op == 7 => Err((14, 0)),
            [op, epoch, arg, rest @ ..]
                if (op == 1 && rest.len() <= 1) || (op == 2 && rest.is_empty()) =>
            {
                if epoch.as_u64() != Some(self.epoch) {
                    return Err((14, 0));
                }
                let plan = self.plan.as_ref().ok_or((14, 0))?;
                if op == 1 {
                    self.daemon.touch(plan);
                    let inputs = match rest.first() {
                        Some(v) => numbers(v, plan.arity())?,
                        None => vec![],
                    };
                    let (outputs, registers) =
                        plan.evaluate(&inputs, arg.as_array().ok_or((9, 0))?)?;
                    let children = outputs
                        .iter()
                        .map(|v| {
                            if v[0] == 1 {
                                bytes(&v[1]).map(Some)
                            } else {
                                Ok(None)
                            }
                        })
                        .collect::<R<Vec<_>>>()?;
                    self.epoch = self.epoch.checked_add(1).ok_or((4, 0))?;
                    self.children = children;
                    self.registers = Some(registers);
                    Ok(Value::Array(vec![
                        1.into(),
                        self.epoch.into(),
                        Value::Array(outputs),
                    ]))
                } else {
                    let k = arg
                        .as_u64()
                        .and_then(|n| usize::try_from(n).ok())
                        .ok_or((15, 0))?;
                    let src = self
                        .children
                        .get(k)
                        .and_then(Option::as_ref)
                        .ok_or((15, k))?
                        .clone();
                    self.load(&src)
                }
            }
            _ => Err((12, 0)),
        }
    }
}

use crate::{Op, calc};
use std::collections::{BTreeMap, BTreeSet};
impl Session {
    fn change(&mut self, epoch: &Value, id: &Value, edit: Option<(&Value, &Value)>) -> R<Value> {
        if epoch.as_u64() != Some(self.epoch) {
            return Err((14, 0));
        }
        let plan = self.plan.as_mut().ok_or((14, 0))?;
        let graph = &plan.graph;
        let regs = self.registers.as_mut().ok_or((24, 0))?;
        let base = plan.reads.len() + plan.pool.len();
        let start = id
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .and_then(|n| n.checked_sub(base))
            .ok_or((24, 0))?;
        if !matches!(graph.code.get(start), Some(Op(1, _, _))) {
            return Err((24, 0));
        }
        let split = graph.code.len();
        let users = self.users.get_or_insert_with(|| {
            let mut u = vec![vec![]; split];
            for (i, &Op(op, a, b)) in graph.code.iter().enumerate() {
                if op >= 32 {
                    u[a as usize].push(i);
                    if a != u64::from(b) {
                        u[b as usize].push(i)
                    }
                }
            }
            for (k, &[tag, i, _]) in graph.roots.iter().enumerate() {
                if tag != 2 {
                    u[i].push(split + k)
                }
            }
            u
        });
        let mut affected = BTreeSet::new();
        let mut todo = vec![start];
        while let Some(i) = todo.pop() {
            if !affected.insert(i) {
                continue;
            }
            if i < split {
                todo.extend_from_slice(&users[i])
            } else if graph.roots[i - split][0] != 0 {
                return Err((24, base + i));
            }
        }
        let Some((value, budget)) = edit else {
            return Ok(json!([
                5,
                self.epoch,
                affected.len(),
                affected.iter().map(|i| i + base).collect::<Vec<_>>()
            ]));
        };
        if budget.as_u64().ok_or((12, 0))? < affected.len() as u64 {
            return Err((4, affected.len()));
        }
        let n = value.as_u64().ok_or((12, 0))?;
        let mut staged = BTreeMap::from([(start, n)]);
        let mut delta = Vec::new();
        for &i in affected.iter().skip(1) {
            if i >= split {
                let k = i - split;
                delta.push([k as u64, staged[&graph.roots[k][1]]]);
            } else {
                let Op(op, a, b) = graph.code[i];
                let read = |v: u64| {
                    staged
                        .get(&(v as usize))
                        .copied()
                        .unwrap_or(regs[v as usize])
                };
                let result = calc(op, read(a), read(u64::from(b))).ok_or((7, base + i))?;
                staged.insert(i, result);
            }
        }
        self.epoch = self.epoch.checked_add(1).ok_or((4, 0))?;
        Arc::make_mut(plan).graph.code[start] = Op(1, n, 0);
        for (i, v) in staged {
            regs[i] = v
        }
        self.children.clear();
        Ok(json!([6, self.epoch, affected.len(), delta]))
    }
}

pub(super) fn numbers(v: &Value, n: usize) -> R<Vec<u64>> {
    let a = v.as_array().ok_or((25, 0))?;
    if a.len() != n {
        return Err((25, a.len()));
    }
    a.iter()
        .enumerate()
        .map(|(i, x)| x.as_u64().ok_or((25, i)))
        .collect()
}
