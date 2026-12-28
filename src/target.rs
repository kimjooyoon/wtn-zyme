use crate::{
    R,
    agent::Reply,
    compile,
    library::{array, byte},
    session::bytes,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::sync::OnceLock;

mod pattern;
pub(crate) use pattern::{Pattern, pack};

pub(super) fn table() -> &'static Value {
    static SCHEMA: OnceLock<Value> = OnceLock::new();
    SCHEMA.get_or_init(|| serde_json::from_str(include_str!("../streams/target.json")).unwrap())
}

struct Command {
    word: Vec<u8>,
    signatures: Vec<Vec<u8>>,
}

fn commands() -> &'static [Command] {
    static COMMANDS: OnceLock<Vec<Command>> = OnceLock::new();
    COMMANDS.get_or_init(|| {
        table()
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
            .map(|(i, row)| {
                assert_eq!(row[0], i);
                Command {
                    word: bytes(&row[1]).unwrap(),
                    signatures: row[3]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|v| bytes(v).unwrap())
                        .collect(),
                }
            })
            .collect()
    })
}

fn encoded_field(kind: u8, data: &[u8]) -> bool {
    let lower_hex = |s: &[u8]| {
        !s.is_empty()
            && s.len().is_multiple_of(2)
            && s.iter().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    };
    match kind {
        0 => {
            !data.is_empty()
                && data.len() <= 20
                && (data.len() == 1 || data[0] != b'0')
                && data.iter().all(u8::is_ascii_digit)
                && std::str::from_utf8(data).is_ok_and(|s| s.parse::<u64>().is_ok())
        }
        1 | 2 => {
            !data.is_empty() && data.len() <= if kind == 1 { 100 } else { 500 } && name(data, false)
        }
        3 => lower_hex(data),
        4 | 5 => data
            .strip_prefix(if kind == 4 {
                b"sha256-".as_slice()
            } else {
                b"check-"
            })
            .is_some_and(|bytes| bytes.len() == 64 && lower_hex(bytes)),
        _ => false,
    }
}

pub(crate) fn statement_id(line: &[u8]) -> Option<usize> {
    let mut fields = line.split(|b| *b == b' ');
    let word = fields.next()?;
    let (id, command) = commands()
        .iter()
        .enumerate()
        .find(|(_, cmd)| cmd.word == word)?;
    let mut values: [&[u8]; 7] = [&[]; 7];
    let mut n = 0;
    for part in fields {
        *values.get_mut(n)? = part;
        n += 1;
    }
    command
        .signatures
        .iter()
        .any(|sig| {
            sig.len() == n
                && sig
                    .iter()
                    .zip(values)
                    .all(|(&ty, value)| encoded_field(ty, value))
        })
        .then_some(id)
}

fn key(body: &[u8]) -> String {
    key_parts([body])
}

fn key_parts<'a>(parts: impl IntoIterator<Item = &'a [u8]>) -> String {
    static PREFIX: OnceLock<Sha256> = OnceLock::new();
    let prefix = PREFIX.get_or_init(|| {
        Sha256::new()
            .chain_update(b"[1,")
            .chain_update(serde_json::to_vec(table()).unwrap())
            .chain_update(b",")
    });
    let mut digest = prefix.clone();
    for part in parts {
        digest.update(part)
    }
    hex::encode(digest.chain_update(b"]").finalize())
}

pub(crate) fn name(data: &[u8], legacy: bool) -> bool {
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

pub(super) fn lower(src: &Value, run: Option<(&Value, &Value)>) -> R<Reply> {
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
            if run.is_none() {
                dependencies.push(j);
            }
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
                let args = array(refs, i)?;
                if args.len() > 7 {
                    return Err((26, i));
                }
                let mut kinds = [0u8; 7];
                let mut inputs = [0usize; 7];
                for (k, v) in args.iter().enumerate() {
                    let n = reference(v)?;
                    kinds[k] = types[n];
                    inputs[k] = n;
                }
                let entry = commands().get(id).ok_or((27, i))?;
                if !entry
                    .signatures
                    .iter()
                    .any(|form| form == &kinds[..args.len()])
                {
                    return Err((26, i));
                }
                if run.is_some() {
                    let at = output.len();
                    let inputs = &inputs[..args.len()];
                    let width = entry.word.len()
                        + 1
                        + inputs
                            .iter()
                            .map(|&j| 1 + (values[j].len() << usize::from(types[j] == 3)))
                            .sum::<usize>();
                    if at + width > 1 << 20 {
                        return Err((4, i));
                    }
                    output.reserve(width);
                    output.extend_from_slice(&entry.word);
                    for &j in inputs {
                        output.push(b' ');
                        if types[j] == 3 {
                            let from = output.len();
                            output.resize(from + values[j].len() * 2, 0);
                            hex::encode_to_slice(&values[j], &mut output[from..])
                                .map_err(|_| (27, i))?;
                        } else {
                            output.extend_from_slice(&values[j])
                        }
                    }
                    output.push(b'\n');
                    offsets.push([i, at, width]);
                } else {
                    semantic = json!([id, table()[id][2], roots.last()]);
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
        Ok(Reply::Events(output, offsets))
    } else {
        Ok(Reply::Json(Value::Array(vec![
            45.into(),
            key.into(),
            Value::Array(vec![params_used.into(), Value::Array(edges), roots.into()]),
        ])))
    }
}
