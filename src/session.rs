use crate::{Plan, R, compile, frontier};
use serde_json::{Value, json};

#[derive(Default)]
pub struct Session {
    epoch: u64,
    registers: Option<Vec<u64>>,
    users: Option<Vec<Vec<usize>>>,
    plan: Option<Plan>,
    children: Vec<Option<Vec<u8>>>,
}

fn bytes(v: &Value) -> R<Vec<u8>> {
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
    fn load(&mut self, src: &[u8]) -> R<Value> {
        let plan = compile(src)?;
        self.epoch = self.epoch.checked_add(1).ok_or((4, 0))?;
        self.children.clear();
        self.registers = None;
        self.users = None;
        let result = json!([0, self.epoch, plan.reads()]);
        self.plan = Some(plan);
        Ok(result)
    }
    pub fn request(&mut self, frame: &Value) -> R<Value> {
        let args = frame.as_array().ok_or((12, 0))?;
        match args.as_slice() {
            [op, src] if op == 0 => self.load(&bytes(src)?),
            [op, src] if op == 4 => Ok(json!([4, compile(&bytes(src)?)?.graph()])),
            [op, src] if op == 3 => Ok(json!([3, frontier(&bytes(src)?)?])),
            [op, epoch, id] if op == 5 => self.change(epoch, id, None),
            [op, epoch, id, value, budget] if op == 6 => {
                self.change(epoch, id, Some((value, budget)))
            }
            [op, epoch] if op == 7 && epoch.as_u64() == Some(self.epoch) => Ok(json!([
                7,
                self.epoch,
                self.plan.as_ref().ok_or((14, 0))?.graph()
            ])),
            [op, epoch, arg] if op == 1 || op == 2 => {
                if epoch.as_u64() != Some(self.epoch) {
                    return Err((14, 0));
                }
                let plan = self.plan.as_ref().ok_or((14, 0))?;
                if op == 1 {
                    let (outputs, registers) = plan.evaluate(arg.as_array().ok_or((9, 0))?)?;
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
        let graph = &mut plan.graph;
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
                    if a != b {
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
                let result = calc(op, read(a), read(b)).ok_or((7, base + i))?;
                staged.insert(i, result);
            }
        }
        self.epoch = self.epoch.checked_add(1).ok_or((4, 0))?;
        graph.code[start] = Op(1, n, 0);
        for (i, v) in staged {
            regs[i] = v
        }
        self.children.clear();
        Ok(json!([6, self.epoch, affected.len(), delta]))
    }
}
