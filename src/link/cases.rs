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
