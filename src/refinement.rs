use crate::{
    Plan, R, compile, extension,
    library::{Bank, array},
    session::{bytes, numbers},
    synthesis,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

fn outcome(p: &Plan, input: &[u64]) -> Value {
    match p.eval_with(input, &[]) {
        Ok(out) => json!([1, out]),
        Err((e, i)) => json!([-1, e, i]),
    }
}

fn candidate(bank: &Bank, proposal: &Value, n: usize, boolean: bool) -> R<(Plan, Value)> {
    let mut local = bank.clone();
    let key = local.insert(proposal[2].clone())?;
    if proposal[3] != key {
        return Err((31, 0));
    }
    let mut cells: Vec<Value> = (0..n).map(|i| json!([10, i])).collect();
    let mut call = vec![12, 0];
    call.extend(0..n);
    cells.push(json!(call));
    cells.push(json!([if boolean { 54 } else { 48 }, n]));
    local.pack_plan(&json!([1, 0, [key], cells]))
}

pub(super) fn run(
    src: &Value,
    seed: &Value,
    constants: &Value,
    ops: &Value,
    limit: &Value,
) -> R<Value> {
    let p = compile(&bytes(src)?)?;
    let [[tag, _, _]] = p.graph.roots.as_slice() else {
        return Err((26, 0));
    };
    if p.effects() != 0 || !p.pool.is_empty() || !matches!(tag, 0 | 9) {
        return Err((26, 0));
    }
    let n = p.arity();
    if !(1..=8).contains(&n) || p.graph.code.len() > 512 {
        return Err((4, 0));
    }
    let seed = array(seed, 0)?;
    let limit = limit
        .as_u64()
        .filter(|v| (1..=100_000).contains(v))
        .ok_or((27, 0))?;
    if !(2..=16).contains(&seed.len()) {
        return Err((27, 0));
    }
    let mut samples = Vec::with_capacity(16);
    for row in seed {
        let input = numbers(row, n)?;
        let out = p.eval_with(&input, &[]).map_err(|_| (7, 0))?;
        samples.push(json!([row, out[0][1]]));
    }
    let bank = Bank::standard()?;
    let mut left = limit;
    let mut history = vec![];
    loop {
        let search = synthesis::report(&bank, &json!(samples), constants, ops, &json!(left))?;
        let proposal = &search[2];
        if proposal[0] == -1 {
            history.push(json!([search[1], null, null, null]));
            return Ok(json!([37, 0, history, proposal]));
        }
        let tried = proposal[1]
            .as_u64()
            .filter(|v| (1..=left).contains(v))
            .ok_or((27, 0))?;
        left -= tried;
        let (q, bundle) = candidate(&bank, proposal, n, *tag == 9)?;
        let query = p.comparison(&q)?;
        let pin = hex::encode(Sha256::digest(query.as_bytes()));
        let Some(input) = extension::witness(&query, n)? else {
            history.push(json!([search[1], proposal[3], pin, null]));
            let wasm = q.wasm()?;
            if extension::solver(&q.obligation(&wasm)?)? != b"unsat\n" {
                return Err((34, 3));
            }
            return Ok(json!([
                37,
                1,
                history,
                bundle,
                hex::encode(Sha256::digest(&wasm))
            ]));
        };
        let expected = outcome(&p, &input);
        let observed = outcome(&q, &input);
        if expected == observed || (expected[0] != 1 && observed[0] != 1) {
            return Err((34, 5));
        }
        history.push(json!([
            search[1],
            proposal[3],
            pin,
            [input, expected, observed]
        ]));
        if expected[0] != 1 {
            return Ok(json!([37, 0, history, expected]));
        }
        if left == 0 || samples.len() == 16 {
            return Ok(json!([37, 0, history, [-1, 32, limit - left]]));
        }
        samples.push(json!([input, expected[1][0][1]]));
    }
}
