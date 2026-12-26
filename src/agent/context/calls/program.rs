fn compile(bank: &Bank, nodes: &[Value]) -> R<crate::Plan> {
    if !(1..=128).contains(&nodes.len()) {
        return Err((4, nodes.len()));
    }
    let mut body = Vec::with_capacity(nodes.len() + 1);
    let mut ty = 1;
    for (i, node) in nodes.iter().enumerate() {
        let parts = array(node, i)?;
        let name = parts.first().and_then(Value::as_str).ok_or((27, i))?;
        let op = match name {
            "arg" => 10,
            "const" => 1,
            _ => 32 + OPS.iter().position(|s| *s == name).ok_or((0, i))? as u8,
        };
        ty = crate::link::ports(op).ok_or((0, i))?.1;
        let mut row = parts.to_vec();
        row[0] = op.into();
        body.push(Value::Array(row));
    }
    body.push(json!([if ty == 4 { 54 } else { 48 }, nodes.len() - 1]));
    let p = bank.product(&json!([1, 0, [], body]))?;
    Ok(p.plan)
}

fn learn(agent: &Agent, examples: Vec<Value>) -> R<Program> {
    let bank = &agent.bank;
    let inferred = crate::synthesis::infer(
        bank,
        &json!(examples),
        &json!([0, 1, 2]),
        &json!((32..=46).collect::<Vec<_>>()),
        &json!(8192),
    )?;
    let def = &inferred[2];
    let mut local = bank.clone();
    let key = local.insert(def.clone())?;
    let n = array(&def[1], 1)?.len();
    let mut body: Vec<Value> = (0..n).map(|i| json!([10, i])).collect();
    let call: Vec<usize> = [12, 0].into_iter().chain(0..n).collect();
    body.push(json!(call));
    body.push(json!([if def[2] == 4 { 54 } else { 48 }, n]));
    let p = local.product(&json!([1, 0, [key], body]))?;
    let plan = agent
        .session
        .daemon
        .build(Kind::Inferred, &p.src, || Ok(p.plan))?;
    Ok(Program { plan, examples })
}

pub(super) fn built(program: Program, id: u32) -> Output {
    let arity = program.plan.arity();
    let mut ops = vec!["check", "focus", "graph", "prove", "image", "compare"];
    if !program.examples.is_empty() {
        ops.extend(["improve", "examples"])
    }
    let next = match example(&program)? {
        Some(row) => json!({"call":"run","ref":id,"args":[row[0]]}),
        None => json!({"call":"focus","ref":id}),
    };
    let first = json!({"arity":arity,"examples":program.examples.len(),"next":next,"ops":ops});
    Ok((vec![first], Retained::Program(Box::new(program))))
}

fn compare(a: &crate::Plan, b: &crate::Plan) -> Output {
    let (method, counterexample) = if a.positive_affine() && b.positive_affine() {
        let mut failed = None;
        for v in [0u64, 1] {
            if a.eval_with(&[v], &[]).ok() != b.eval_with(&[v], &[]).ok() {
                failed = Some(vec![v]);
                break;
            }
        }
        ("two_points", failed)
    } else {
        let q = a.comparison(b)?;
        let failed = crate::extension::witness(&q, a.arity())?;
        if let Some(args) = &failed
            && a.eval_with(args, &[]).ok() == b.eval_with(args, &[]).ok()
        {
            return Err((34, 5));
        }
        ("QF_BV", failed)
    };
    rows(vec![
        json!({"equal":counterexample.is_none(),"method":method,"counterexample":counterexample}),
    ])
}

fn focus(program: &Program, args: &[Value]) -> Output {
    let g = &program.plan.graph;
    let idx = |v: &Value| {
        v.as_u64()
            .and_then(|x| usize::try_from(x).ok())
            .ok_or((27, 0))
    };
    let (start, depth) = match args {
        [] => (g.roots[0][1], 1),
        [node] => (idx(node)?, 1),
        [node, d] => (idx(node)?, idx(d)?),
        _ => return Err((25, args.len())),
    };
    if start >= g.code.len() || depth > 4 {
        return Err((25, 0));
    }
    let mut queue = vec![(start, depth)];
    let mut out = vec![];
    while out.len() < queue.len() {
        let (i, remaining) = queue[out.len()];
        let crate::Op(op, a, b) = g.code[i];
        let value = match op {
            1 => json!([i, "const", "u64", a]),
            10 => json!([i, "arg", "u64", a]),
            32..=46 => {
                let parents = [a as usize, b as usize];
                if remaining > 0 {
                    for node in parents {
                        if !queue.iter().any(|&(j, _)| j == node) {
                            queue.push((node, remaining - 1));
                        }
                    }
                }
                let ty = if crate::signature(op).unwrap()[2] == 4 {
                    "bit"
                } else {
                    "u64"
                };
                json!([i, OPS[op as usize - 32], ty, parents])
            }
            _ => return Err((26, i)),
        };
        out.push(value)
    }
    rows(out)
}

fn packed(agent: &Agent, id: u8, args: &[Value]) -> Output {
    let mut data = Vec::new();
    let width;
    if id == 67 || id == 68 {
        let items = if id == 68 {
            let [earned, has, pairs] = args else {
                return Err((25, 0));
            };
            let items = array(pairs, 2)?;
            data.extend_from_slice(&(items.len() as u32).to_le_bytes());
            for x in [earned, has] {
                data.extend_from_slice(&x.as_u64().ok_or((27, 0))?.to_le_bytes())
            }
            width = 7;
            items
        } else {
            data.extend_from_slice(&(args.len() as u32).to_le_bytes());
            width = 2;
            args
        };
        for (i, item) in items.iter().enumerate() {
            let pair = numbers(item, 2).map_err(|(e, _)| (e, i))?;
            if pair[1] > 1 {
                return Err((27, i));
            }
            data.extend_from_slice(&pair[0].to_le_bytes());
            data.push(pair[1] as u8);
        }
    } else {
        let sig = &Catalog::get()?.index[1][id as usize];
        let n = sig[2].as_u64().unwrap() as usize + usize::from(id == 4);
        width = array(&sig[5][3], 0)?.len();
        let mut add = |row: &[Value], i| -> R<()> {
            if row.len() != n {
                return Err((25, i));
            }
            for x in row {
                data.extend_from_slice(&x.as_u64().ok_or((27, i))?.to_le_bytes());
            }
            Ok(())
        };
        if args.first().is_some_and(Value::is_array) {
            for (i, row) in args.iter().enumerate() {
                add(array(row, i)?, i)?
            }
        } else {
            add(args, 0)?
        }
    }
    let out = agent.packed(id, &data)?;
    rows(
        out.chunks_exact(8 * width)
            .map(|b| {
                json!(
                    b.as_chunks::<8>()
                        .0
                        .iter()
                        .map(|x| u64::from_le_bytes(*x))
                        .collect::<Vec<_>>()
                )
            })
            .collect(),
    )
}

fn ledger(args: &[Value]) -> Output {
    use crate::book::tape::{ALL, columns};
    let (mask, args) = match args {
        [n, rest @ ..] if n.is_number() => {
            if rest.is_empty() {
                return Err((25, 0));
            }
            (columns(n.as_u64().ok_or((27, 0))?)?, rest)
        }
        _ => (ALL, args),
    };
    let mut book = crate::book::Book::<64, true>::default();
    let mut out = Vec::with_capacity(args.len());
    for (i, item) in args.iter().enumerate() {
        let [op, a, b, n] = array(item, i)? else {
            return Err((25, i));
        };
        let id = if let Some(op) = op.as_u64() {
            op
        } else {
            EVENTS.iter().position(|s| op == s).ok_or((0, i))? as u64
        };
        let word = |v: &Value| v.as_u64().ok_or((27, i));
        let receipt = book.apply([id, word(a)?, word(b)?, word(n)?])?;
        let mut selected = Vec::with_capacity(mask.count_ones() as usize);
        let mut flags = mask;
        while flags != 0 {
            selected.push(Value::from(receipt[flags.trailing_zeros() as usize]));
            flags &= flags - 1;
        }
        out.push(Value::Array(selected));
    }
    rows(out)
}
