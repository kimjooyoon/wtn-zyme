use crate::{
    R, calc,
    library::{Bank, array, byte, hash},
    signature,
};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy)]
enum Term {
    Arg(usize),
    Lit(u64),
    Op(u8, usize, usize),
}
struct Expr {
    term: Term,
    ty: u8,
    mask: u8,
    column: Vec<u64>,
}

fn emit(
    i: usize,
    expr: &[Expr],
    n: usize,
    body: &mut Vec<Value>,
    map: &mut HashMap<usize, usize>,
) -> usize {
    if let Some(&id) = map.get(&i) {
        return id;
    }
    let row = match expr[i].term {
        Term::Arg(id) => return id,
        Term::Lit(k) => json!([1, k]),
        Term::Op(op, a, b) => {
            let lhs = emit(a, expr, n, body, map);
            let rhs = emit(b, expr, n, body, map);
            json!([op, lhs, rhs])
        }
    };
    let j = n + body.len();
    body.push(row);
    map.insert(i, j);
    j
}

pub(super) fn infer(
    bank: &Bank,
    cases: &Value,
    nums: &Value,
    ops: &Value,
    budget: &Value,
) -> R<Value> {
    search(bank, cases, nums, ops, budget, &mut [[0; 6]; 5])
}

pub(super) fn report(
    bank: &Bank,
    cases: &Value,
    nums: &Value,
    ops: &Value,
    budget: &Value,
) -> R<Value> {
    let mut counts = [[0; 6]; 5];
    let reply = match search(bank, cases, nums, ops, budget, &mut counts) {
        Ok(v) => v,
        Err((32, n)) => json!([-1, 32, n]),
        Err(e) => return Err(e),
    };
    Ok(json!([33, counts, reply]))
}

fn search(
    bank: &Bank,
    cases: &Value,
    nums: &Value,
    ops: &Value,
    budget: &Value,
    counts: &mut [[usize; 6]; 5],
) -> R<Value> {
    let cases = array(cases, 1)?;
    let nums = array(nums, 2)?;
    let ops = array(ops, 3)?;
    let limit = budget
        .as_u64()
        .filter(|n| (1..=100_000).contains(n))
        .ok_or((4, 4))? as usize;
    if !(2..=16).contains(&cases.len()) || nums.len() > 16 || !(1..=15).contains(&ops.len()) {
        return Err((4, 0));
    }
    let n = array(&cases[0][0], 0)?.len();
    if !(1..=8).contains(&n) {
        return Err((25, n));
    }
    let output = if cases[0][1].is_boolean() { 4 } else { 1 };
    let mut tests = vec![];
    let mut target = vec![];
    let mut expr: Vec<_> = (0..n)
        .map(|i| Expr {
            term: Term::Arg(i),
            ty: 1,
            mask: 1 << i,
            column: vec![],
        })
        .collect();
    for (j, row) in cases.iter().enumerate() {
        let [args, y] = array(row, j)? else {
            return Err((27, j));
        };
        let inputs = array(args, j)?;
        if inputs.len() != n {
            return Err((25, j));
        }
        for (e, x) in expr.iter_mut().zip(inputs) {
            e.column.push(x.as_u64().ok_or((27, j))?);
        }
        target.push(
            if output == 1 {
                y.as_u64()
            } else {
                y.as_bool().map(u64::from)
            }
            .ok_or((27, j))?,
        );
        tests.push(json!([args, [], y]));
    }
    for v in nums {
        let k = v.as_u64().ok_or((27, 2))?;
        expr.push(Expr {
            term: Term::Lit(k),
            ty: 1,
            mask: 0,
            column: vec![k; cases.len()],
        });
    }
    let ops = ops
        .iter()
        .map(|op| {
            let op = byte(op, 3)?;
            Ok((op, signature(op).ok_or((0, 3))?))
        })
        .collect::<R<Vec<_>>>()?;
    let mut seen = HashSet::new();
    let mut layers = Vec::with_capacity(6);
    layers.push(0..expr.len());
    let full = u8::MAX >> (8 - n);
    let mut tried = 0;
    for cost in 1..=5 {
        let start = expr.len();
        for left in 0..cost {
            for a in layers[left].clone() {
                for b in layers[cost - 1 - left].clone() {
                    for &(op, [l, r, t]) in &ops {
                        if tried == limit || expr.len() >= 16384 {
                            return Err((32, tried));
                        }
                        tried += 1;
                        let (x, y) = (&expr[a], &expr[b]);
                        let row = &mut counts[cost - 1];
                        row[0] += 1;
                        if (x.ty, y.ty) != (l, r) {
                            row[1] += 1;
                            continue;
                        }
                        if a > b && matches!(op, 32 | 34 | 36 | 37 | 40..=42 | 44 | 46) {
                            row[2] += 1;
                            continue;
                        }
                        let mask = x.mask | y.mask;
                        let Some(column) = x
                            .column
                            .iter()
                            .zip(&y.column)
                            .map(|(&u, &v)| calc(op, u, v))
                            .collect::<Option<Vec<_>>>()
                        else {
                            row[3] += 1;
                            continue;
                        };
                        if !seen.insert((t, mask, column.clone())) {
                            row[4] += 1;
                            continue;
                        }
                        row[5] += 1;
                        let success = t == output && mask == full && column == target;
                        expr.push(Expr {
                            term: Term::Op(op, a, b),
                            ty: t,
                            mask,
                            column,
                        });
                        if success {
                            let mut body = vec![];
                            emit(expr.len() - 1, &expr, n, &mut body, &mut HashMap::new());
                            let def = json!([1, vec![1; n], output, 0, [], body, tests]);
                            let key = bank.clone().insert(def.clone())?;
                            if key != hash(&def) {
                                return Err((31, 0));
                            }
                            return Ok(json!([24, tried, def, key]));
                        }
                    }
                }
            }
        }
        layers.push(start..expr.len());
    }
    Err((32, tried))
}

pub(super) fn refine(
    bank: &Bank,
    seed: &Value,
    checks: &Value,
    nums: &Value,
    ops: &Value,
    budget: &Value,
) -> R<Value> {
    let mut cases = array(seed, 1)?.to_vec();
    let holdout = array(checks, 2)?;
    let mut left = budget
        .as_u64()
        .filter(|n| (1..=100_000).contains(n))
        .ok_or((4, 5))?;
    if !(1..=1024).contains(&holdout.len()) || !(2..=16).contains(&cases.len()) {
        return Err((4, 0));
    }
    let n = array(&cases[0][0], 0)?.len();
    let boolean = cases[0][1].is_boolean();
    let mut tests = vec![];
    for (i, row) in holdout.iter().enumerate() {
        let [input, y] = array(row, i)? else {
            return Err((27, i));
        };
        let target = if boolean {
            y.as_bool().map(u64::from)
        } else {
            y.as_u64()
        }
        .ok_or((27, i))?;
        tests.push((crate::session::numbers(input, n)?, target));
    }
    let mut history = vec![];
    loop {
        let result = report(bank, &json!(cases), nums, ops, &json!(left))?;
        let r = &result[2];
        if r[0] == -1 {
            history.push(json!([result[1], null, null]));
            return Ok(json!([35, history, r]));
        }
        left -= r[1].as_u64().ok_or((27, 0))?;
        let mut local = bank.clone();
        let key = local.insert(r[2].clone())?;
        let mut body: Vec<Value> = (0..n).map(|i| json!([10, i])).collect();
        let mut call = vec![12, 0];
        call.extend(0..n);
        body.push(json!(call));
        body.push(json!([if boolean { 54 } else { 48 }, n]));
        let p = local.product(&json!([1, 0, [key], body]))?;
        let mut k = p.plan.kernel()?;
        let mut mismatch = None;
        for (i, (input, want)) in tests.iter().enumerate() {
            let got = k.apply(input).map(|out| out[0]);
            if got != Ok(*want) {
                let observed = match got {
                    Ok(x) => json!([0, x]),
                    Err((e, j)) => json!([-1, e, j]),
                };
                mismatch = Some((i, observed));
                break;
            }
        }
        history.push(json!([result[1], key, mismatch]));
        let Some((i, _)) = mismatch else {
            return Ok(json!([35, history, r]));
        };
        if left == 0 || cases.len() == 16 {
            return Ok(json!([
                35,
                history,
                [-1, 32, budget.as_u64().unwrap() - left]
            ]));
        }
        cases.push(holdout[i].clone());
    }
}
