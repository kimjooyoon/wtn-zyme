use crate::library::{Bank, array, byte};
use crate::{LIMIT, Plan, R, compile, signature, symbol};
use serde_json::{Value, json};

struct Open {
    types: Vec<u8>,
    unused: Vec<usize>,
    missing: Vec<usize>,
}

pub(super) fn bits(op: u8) -> u8 {
    let tag = match op {
        16..=18 => return 1,
        48 => 0,
        49 => 1,
        50 => 2,
        51 => 3,
        52 => 7,
        53 => 8,
        54 => 9,
        64..=66 => op - 60,
        _ => return 0,
    };
    crate::graph::sink(tag as usize).unwrap()[1]
}

struct Inst {
    ty: u8,
    bytes: Vec<u8>,
    edges: Vec<usize>,
}

#[derive(Default)]
struct Flat {
    ops: Vec<Inst>,
    work: usize,
}

pub(super) fn ports(op: u8) -> Option<(Vec<u8>, u8)> {
    Some(match op {
        1 | 10 | 18 => (vec![], 1),
        2 => (vec![], 2),
        3 => (vec![], 3),
        16 | 17 => (vec![2], 1),
        48 => (vec![1], 0),
        49 => (vec![4, 3, 3], 0),
        50 => (vec![3], 0),
        51..=53 => (vec![1, 3], 0),
        54 => (vec![4], 0),
        64 => (vec![2, 1], 0),
        65 => (vec![2, 2, 1], 0),
        66 => (vec![2, 1, 3], 0),
        _ => {
            let [a, b, c] = signature(op)?;
            (vec![a, b], c)
        }
    })
}

fn immediate(op: u8, v: &Value, id: usize) -> R<Vec<u8>> {
    let mut src = vec![op];
    let bad = (27, id);
    match op {
        1 => {
            let n = v.as_u64().ok_or(bad)?;
            if n < 128 {
                return Ok(vec![128 + n as u8]);
            }
            src.extend(n.to_le_bytes())
        }
        2 => {
            let s = v.as_str().filter(|s| symbol(s)).ok_or((5, id))?;
            src.push(s.len() as u8);
            src.extend(s.as_bytes());
        }
        3 => {
            let a = array(v, id)?;
            if a.len() > LIMIT {
                return Err((4, id));
            }
            src.extend((a.len() as u16).to_le_bytes());
            for x in a {
                src.push(byte(x, id)?)
            }
        }
        10 => src.push(byte(v, id)?),
        _ => return Err(bad),
    }
    Ok(src)
}

impl Flat {
    fn add(&mut self, ty: u8, bytes: Vec<u8>, edges: Vec<usize>) -> R<usize> {
        let id = self.ops.len();
        self.work += bytes.len();
        if self.work > LIMIT || id >= 4092 {
            return Err((4, id));
        }
        self.ops.push(Inst { ty, bytes, edges });
        Ok(id)
    }
    fn argument(&mut self, ty: u8, v: &Value, id: usize) -> R<usize> {
        match ty {
            1 | 2 => self.add(ty, immediate(ty, v, id)?, vec![]),
            4 => {
                let b = v.as_bool().ok_or((27, id))?;
                let l = self.add(1, vec![128 + b as u8], vec![])?;
                let r = self.add(1, vec![129], vec![])?;
                self.add(4, vec![40], vec![l, r])
            }
            _ => Err((27, id)),
        }
    }
    fn apply(
        &mut self,
        bank: &Bank,
        deps: &[String],
        body: &[Value],
        mut ids: Vec<usize>,
        result: u8,
        depth: usize,
    ) -> R<Option<Open>> {
        if depth > 16 || (body.is_empty() && result != 255) || body.len() > 2048 {
            return Err((4, depth));
        }
        let mut linked = vec![false; deps.len()];
        let mut used = vec![false; ids.len()];
        for node in body {
            let j = ids.len();
            let bad = (27, j);
            let cell = array(node, j)?;
            let op = byte(cell.first().ok_or(bad)?, j)?;
            if !matches!(result, 0 | 255) && !matches!(op,1|2|12|16..=18|32..=46) {
                return Err((26, j));
            }
            let dst = if matches!(op, 1..=3 | 10) {
                if cell.len() != 2 {
                    return Err(bad);
                }
                self.add(ports(op).unwrap().1, immediate(op, &cell[1], j)?, vec![])?
            } else {
                let callee = if op == 12 {
                    let k = byte(cell.get(1).ok_or(bad)?, j)? as usize;
                    let digest = deps.get(k).ok_or((28, j))?;
                    linked[k] = true;
                    Some(bank.get(digest)?)
                } else {
                    None
                };
                let (params, ty, offset) = if let Some(f) = callee {
                    (f.inputs.clone(), f.output, 2)
                } else {
                    let (params, ty) = ports(op).ok_or((0, j))?;
                    (params, ty, 1)
                };
                if cell.len() != params.len() + offset {
                    return Err(bad);
                }
                let mut inputs = Vec::with_capacity(params.len());
                for (v, t) in cell[offset..].iter().zip(params) {
                    let n = v
                        .as_u64()
                        .and_then(|x| usize::try_from(x).ok())
                        .ok_or(bad)?;
                    let &i = ids.get(n).ok_or(bad)?;
                    if self.ops[i].ty != t {
                        return Err((3, j));
                    }
                    used[n] = true;
                    inputs.push(i);
                }
                if let Some(f) = callee {
                    self.apply(bank, &f.deps, f.body(), inputs, ty, depth + 1)?;
                    self.ops.len() - 1
                } else {
                    self.add(ty, vec![op], inputs)?
                }
            };
            ids.push(dst);
            used.push(self.ops[dst].ty == 0)
        }
        if result == 255 {
            let absent = |a: Vec<bool>| {
                a.into_iter()
                    .enumerate()
                    .filter_map(|(i, b)| (!b).then_some(i))
                    .collect()
            };
            return Ok(Some(Open {
                types: ids.into_iter().map(|i| self.ops[i].ty).collect(),
                unused: absent(used),
                missing: absent(linked),
            }));
        }
        if result != 0 {
            if self.ops[*ids.last().unwrap()].ty != result {
                return Err((3, ids.len() - 1));
            }
            *used.last_mut().unwrap() = true;
        }
        if let Some(i) = used.iter().position(|b| !*b) {
            return Err((29, i));
        }
        if let Some(i) = linked.iter().position(|b| !*b) {
            return Err((28, i));
        }
        Ok(None)
    }
    fn schedule(&mut self) {
        let mut visited = vec![false; self.ops.len()];
        let mut map = vec![0usize; self.ops.len()];
        let mut order = Vec::with_capacity(self.ops.len());
        for i in 0..self.ops.len() {
            if self.ops[i].ty != 0 {
                continue;
            }
            let mut todo = vec![(i, false)];
            while let Some((j, exit)) = todo.pop() {
                if exit {
                    map[j] = order.len();
                    order.push(j);
                } else if !visited[j] {
                    visited[j] = true;
                    todo.push((j, true));
                    for &a in self.ops[j].edges.iter().rev() {
                        todo.push((a, false))
                    }
                }
            }
        }
        let mut ops: Vec<_> = self.ops.drain(..).map(Some).collect();
        for j in order {
            let mut inst = ops[j].take().unwrap();
            for a in &mut inst.edges {
                *a = map[*a]
            }
            self.ops.push(inst)
        }
    }
    fn lower(mut self, effects: u8) -> R<(Vec<u8>, Plan)> {
        self.schedule();
        let mut count = vec![0usize; self.ops.len()];
        let mut slot = vec![0usize; self.ops.len()];
        for ins in &self.ops {
            for &id in &ins.edges {
                count[id] += 1
            }
        }
        let mut stack = Vec::new();
        let mut src = Vec::with_capacity(self.work);
        for (id, ins) in self.ops.into_iter().enumerate() {
            for &edge in &ins.edges {
                count[edge] -= 1
            }
            let take = (0..=ins.edges.len())
                .rev()
                .find(|&n| {
                    stack.ends_with(&ins.edges[..n])
                        && ins.edges[..n].iter().all(|i| count[*i] == 0)
                })
                .unwrap();
            for (temp, &edge) in ins.edges[take..].iter().enumerate() {
                let depth = stack.len() + temp - 1 - slot[edge];
                if depth == 0 {
                    src.push(4)
                } else {
                    src.push(11);
                    src.extend((depth as u16).to_le_bytes());
                }
            }
            stack.truncate(stack.len() - take);
            src.extend(ins.bytes);
            if ins.ty != 0 {
                slot[id] = stack.len();
                stack.push(id);
            }
            while stack.last().is_some_and(|&i| count[i] == 0) {
                stack.pop();
                src.push(6)
            }
        }
        let plan = compile(&src)?;
        if plan.effects() != effects {
            return Err((26, plan.effects() as usize));
        }
        Ok((src, plan))
    }
}

pub(super) fn check_case(bank: &Bank, f: &crate::library::Definition, case: &Value) -> R<bool> {
    let [args, answers, expect] = array(case, 0)? else {
        return Err((27, 0));
    };
    let args = array(args, 0)?;
    if args.len() != f.inputs.len() {
        return Err((25, args.len()));
    }
    let mut flat = Flat::default();
    let mut ids = vec![];
    for (i, (&ty, v)) in f.inputs.iter().zip(args).enumerate() {
        ids.push(flat.argument(ty, v, i)?);
    }
    flat.apply(bank, &f.deps, f.body(), ids, f.output, 1)?;
    flat.add(
        0,
        vec![if f.output == 1 { 48 } else { 54 }],
        vec![flat.ops.len() - 1],
    )?;
    let (_, p) = flat.lower(f.effects)?;
    let out = p.eval(array(answers, 0)?)?;
    Ok(out[0][1] == *expect)
}

pub(super) fn link(
    bank: &Bank,
    effects: u8,
    deps: &[String],
    body: &[Value],
) -> R<(Vec<u8>, Plan)> {
    let mut flat = Flat::default();
    flat.apply(bank, deps, body, vec![], 0, 0)?;
    flat.lower(effects)
}

pub(super) fn next(bank: &Bank, mask: u8, deps: &[String], body: &[Value]) -> R<Value> {
    let mut flat = Flat::default();
    let open = flat.apply(bank, deps, body, vec![], 255, 0)?.unwrap();
    let active = flat.ops.iter().fold(0, |m, i| m | bits(i.bytes[0]));
    if active & !mask != 0 {
        return Err((26, active as usize));
    }
    let mut present = [false; 5];
    for &t in &open.types {
        present[t as usize] = true
    }
    let possible =
        |args: &[u8], eff: u8| args.iter().all(|&t| present[t as usize]) && eff & !mask == 0;
    let mut ops = vec![];
    let mut calls = vec![];
    if body.len() < 2048 && flat.ops.len() < 4092 {
        for op in 1..=66 {
            if let Some((params, _)) = ports(op)
                && possible(&params, bits(op))
            {
                ops.push(op)
            }
        }
        for (i, k) in deps.iter().enumerate() {
            let f = bank.get(k)?;
            if possible(&f.inputs, f.effects) {
                calls.push(i)
            }
        }
    }
    let ready = !body.is_empty()
        && open.unused.is_empty()
        && open.missing.is_empty()
        && flat.lower(mask).is_ok();
    Ok(json!([
        11,
        open.types,
        open.unused,
        open.missing,
        ops,
        calls,
        ready,
        active
    ]))
}

pub(super) fn expanded(bank: &Bank, product: &crate::library::Product) -> R<Vec<Vec<u64>>> {
    if product.plan.effects() != 0 {
        return Err((26, 0));
    }
    let mut flat = Flat::default();
    let deps = array(&product.spec[2], 2)?
        .iter()
        .map(|v| v.as_str().map(String::from).ok_or((28, 0)))
        .collect::<R<Vec<_>>>()?;
    flat.apply(bank, &deps, array(&product.spec[3], 3)?, vec![], 0, 0)?;
    if flat.ops.len() > 256 {
        return Err((4, flat.ops.len()));
    }
    flat.ops
        .into_iter()
        .enumerate()
        .map(|(i, ins)| {
            Ok(match ins.bytes.as_slice() {
                [x] if *x >= 128 => vec![1, (x - 128) as u64],
                [1, data @ ..] => {
                    vec![1, u64::from_le_bytes(data.try_into().map_err(|_| (27, i))?)]
                }
                [10, n] => vec![10, *n as u64],
                [op @ (32..=46 | 48 | 54)] => std::iter::once(*op as u64)
                    .chain(ins.edges.into_iter().map(|n| n as u64))
                    .collect(),
                _ => return Err((26, i)),
            })
        })
        .collect()
}
