use super::{Agent, BYTES, R, Value, indexed, json, pack};
use sha2::{Digest, Sha256};

fn compile(rows: &Value, allow_index: bool) -> Option<(u16, Vec<u8>, Vec<u8>)> {
    let (original, frame) = pack(rows)?;
    let step = frame[2].as_u64()?.try_into().ok()?;
    let plain = serde_json::to_vec(&(71, rows)).ok()?;
    if plain.len() != original {
        return None;
    }
    let reply = Agent::stream_bundle(&plain)?;
    let mut program = serde_json::to_vec(&frame).ok()?;
    if program.len() >= original {
        program = plain;
    }
    if allow_index
        && let Some((candidate, n)) = indexed::encode(rows, &frame[2])
        && n < program.len()
    {
        program = serde_json::to_vec(&candidate).ok()?;
        if program.len() != n {
            return None;
        }
    }
    if program.len() != original && Agent::stream_columns(&program).as_deref() != Some(&reply) {
        return None;
    }
    Some((step, program, reply))
}

impl Agent {
    pub fn compile_previews(rows: &Value, allow_index: bool) -> R<(u16, Vec<u8>, Vec<u8>)> {
        compile(rows, allow_index).ok_or((27, 2))
    }
}

pub(super) fn request(rows: &Value, input: &Value, output: &Value) -> R<Value> {
    let cap = |v: &Value, k, max| {
        v.as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .filter(|&n| n <= max)
            .ok_or((27, k))
    };
    let a = cap(input, 3, BYTES + 64)?;
    let b = cap(output, 4, BYTES)?;
    let (code, program, answer) = Agent::compile_previews(rows, true)?;
    let digest = |s: &[u8]| hex::encode(Sha256::digest(s));
    let size = program.len();
    let choice = if size <= a && answer.len() <= b {
        serde_json::from_slice(&program).map_err(|_| (31, 2))?
    } else {
        Value::Null
    };
    Ok(Value::Array(vec![
        64.into(),
        116.into(),
        json!([code, size, answer.len()]),
        json!([digest(&program), digest(&answer)]),
        choice,
        false.into(),
    ]))
}
