use crate::{
    R, compile,
    library::{array, byte},
    session::bytes,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::sync::OnceLock;

pub(super) fn table() -> &'static Value {
    static SCHEMA: OnceLock<Value> = OnceLock::new();
    SCHEMA.get_or_init(|| serde_json::from_str(include_str!("../streams/target.json")).unwrap())
}

fn key(body: &[u8]) -> String {
    static PREFIX: OnceLock<Sha256> = OnceLock::new();
    let prefix = PREFIX.get_or_init(|| {
        Sha256::new()
            .chain_update(b"[1,")
            .chain_update(serde_json::to_vec(table()).unwrap())
            .chain_update(b",")
    });
    hex::encode(
        prefix
            .clone()
            .chain_update(body)
            .chain_update(b"]")
            .finalize(),
    )
}

fn name(data: &[u8], legacy: bool) -> bool {
    let ascii = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.');
    if !legacy || data.is_ascii() {
        return data.iter().copied().all(ascii);
    }
    std::str::from_utf8(data).is_ok_and(|s| {
        s.chars()
            .all(|ch| (ch.is_ascii() && ascii(ch as u8)) || ('\u{ac00}'..='\u{d7a3}').contains(&ch))
    })
}

fn field(kind: u8, v: &Value, i: usize, legacy: bool) -> R<Vec<u8>> {
    if kind == 0 {
        return Ok(v.as_u64().ok_or((27, i))?.to_string().into_bytes());
    }
    let data = bytes(v)?;
    match kind {
        1 | 2 => {
            if data.is_empty()
                || data.len() > if kind == 1 { 100 } else { 500 }
                || !name(&data, legacy)
            {
                return Err((27, i));
            }
        }
        3 if !data.is_empty() => (),
        _ => return Err((27, i)),
    }
    Ok(data)
}

pub(super) fn lower(src: &Value, run: Option<(&Value, &Value)>) -> R<Value> {
    let [version, body] = array(src, 0)? else {
        return Err((27, 0));
    };
    let body = array(body, 0)?;
    let legacy = version == 1;
    if (!legacy && version != 2) || !(1..=4096).contains(&body.len()) {
        return Err((4, body.len()));
    }
    let key = {
        let encoded = serde_json::to_vec(src).unwrap();
        if encoded.len() > 1 << 20 {
            return Err((4, body.len()));
        }
        key(&encoded)
    };
    let params = if let Some((pin, input)) = run {
        if pin != &key {
            return Err((31, 0));
        }
        array(input, 1)?
    } else {
        &[]
    };
    let mut values: Vec<Vec<u8>> = Vec::with_capacity(body.len());
    let mut types = Vec::with_capacity(body.len());
    let mut edges = Vec::with_capacity(if run.is_some() { 0 } else { body.len() });
    let mut params_used = vec![];
    let mut roots = vec![];
    let mut used = vec![false; body.len()];
    let mut output = vec![];
    let mut offsets = vec![];
    let mut budget = 1usize << 22;
    for (i, node) in body.iter().enumerate() {
        let mut dependencies = vec![];
        let mut reference = |v: &Value| -> R<usize> {
            let j = v
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .filter(|&n| n < i && types[n] != 6)
                .ok_or((23, i))?;
            used[j] = true;
            dependencies.push(j);
            Ok(j)
        };
        let mut semantic = Value::Null;
        let (ty, data) = match array(node, i)? {
            [op, k, value] if op == 0 => {
                let ty = byte(k, i)?;
                (ty, field(ty, value, i, legacy)?)
            }
            [op, k] if op == 1 => {
                let ty = byte(k, i)?;
                if ty > 3 {
                    return Err((26, i));
                }
                let n = params_used.len();
                params_used.push(ty);
                (
                    ty,
                    if run.is_some() {
                        field(ty, params.get(n).ok_or((25, n))?, i, legacy)?
                    } else {
                        vec![]
                    },
                )
            }
            [op, v] if op == 2 || op == 3 => {
                let n = reference(v)?;
                if types[n] != 3 {
                    return Err((26, i));
                }
                let ty = if op == 2 { 4 } else { 5 };
                let mut value = vec![];
                if run.is_some() {
                    budget = budget.checked_sub(values[n].len()).ok_or((4, i))?;
                    value.extend(if ty == 4 {
                        b"sha256-".as_slice()
                    } else {
                        b"check-"
                    });
                    value.extend(hex::encode(Sha256::digest(&values[n])).bytes())
                }
                (ty, value)
            }
            [op, src, args] if op == 4 => {
                let plan = compile(&bytes(src)?)?;
                if plan.effects() != 0
                    || plan.graph.roots.len() != 1
                    || plan.graph.roots[0][0] != 0
                    || plan.arity() != array(args, i)?.len()
                {
                    return Err((26, i));
                }
                budget = budget
                    .checked_sub(plan.graph.code.len() * 16)
                    .ok_or((4, i))?;
                let mut inputs = vec![];
                for v in array(args, i)? {
                    let n = reference(v)?;
                    if types[n] != 0 {
                        return Err((26, i));
                    }
                    if run.is_some() {
                        inputs.push(
                            std::str::from_utf8(&values[n])
                                .ok()
                                .and_then(|s| s.parse::<u64>().ok())
                                .ok_or((27, i))?,
                        )
                    }
                }
                if run.is_none() {
                    semantic = plan.graph();
                }
                let value = if run.is_some() {
                    plan.kernel()?.apply(&inputs).map_err(|(e, _)| (e, i))?[0]
                        .to_string()
                        .into_bytes()
                } else {
                    vec![]
                };
                (0, value)
            }
            [op, id, refs] if op == 5 => {
                let id = byte(id, i)? as usize;
                let entry = &table()[id];
                let args = array(refs, i)?;
                if args.len() > 7 {
                    return Err((26, i));
                }
                let mut kinds = [0u8; 7];
                for (k, v) in args.iter().enumerate() {
                    let n = reference(v)?;
                    kinds[k] = types[n];
                }
                if !array(&entry[3], i)?.iter().any(|form| {
                    form.as_array().is_some_and(|xs| {
                        xs.len() == args.len() && xs.iter().zip(kinds).all(|(t, k)| *t == k)
                    })
                }) {
                    return Err((26, i));
                }
                if run.is_some() {
                    let at = output.len();
                    output.extend(bytes(&entry[1])?);
                    for &j in &dependencies {
                        output.push(b' ');
                        if types[j] == 3 {
                            output.extend(hex::encode(&values[j]).bytes())
                        } else {
                            output.extend_from_slice(&values[j])
                        }
                    }
                    output.push(b'\n');
                    if output.len() > 1 << 20 {
                        return Err((4, i));
                    }
                    offsets.push([i, at, output.len() - at]);
                }
                if run.is_none() {
                    semantic = json!([id, entry[2], roots.last()]);
                    roots.push(i);
                }
                used[i] = true;
                (6, vec![])
            }
            _ => return Err((27, i)),
        };
        budget = budget.checked_sub(data.len()).ok_or((4, i))?;
        values.push(data);
        types.push(ty);
        if run.is_none() {
            edges.push(json!([ty, dependencies, semantic]));
        }
    }
    if let Some(i) = used.iter().position(|u| !*u) {
        return Err((23, i));
    }
    if run.is_some() {
        if params_used.len() != params.len() {
            return Err((25, params.len()));
        }
        Ok(json!([46, output, offsets]))
    } else {
        Ok(Value::Array(vec![
            45.into(),
            key.into(),
            Value::Array(vec![params_used.into(), Value::Array(edges), roots.into()]),
        ]))
    }
}
