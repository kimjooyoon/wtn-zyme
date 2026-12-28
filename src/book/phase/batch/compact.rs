use super::{Batch, HEAD, MAX_FRAME, R, Value, json, post, runs, sweep};
use sha2::{Digest, Sha256};
use std::io;
mod solver;
#[cfg(test)]
mod tests;

pub(in crate::book) const OP: u8 = 133;

pub(crate) fn templates() -> impl Iterator<Item = Value> {
    let select = json!([64,OP,{"1":[0]},1+14*sweep::MAX_ROWS]);
    let roots = json!([{"0":[0,2]},{"0":[1]}]);
    [
        json!(["phase_minimize",["ranges_or_receipt","ranges_B"],[1,2,[[64,OP,{"1":[0]},{"1":[1]}]],[{"0":[0]}]]]),
        json!(["phase_read_min",["ranges_or_receipt","revision","reply_B"],
            [1,3,[select,[64,132,{"1":[1]},{"0":[0,4]},{"1":[2]}]],roots]]),
        json!(["phase_quote_min",["ranges_or_receipt","pre_revision","key45","src2","params"],
            [1,5,[select,[64,131,{"1":[1]},{"1":[2]},{"1":[3]},{"1":[4]},{"0":[0,4]},0]],roots]])
    ].into_iter()
}

struct Count(usize);
impl io::Write for Count {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 += bytes.len();
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
fn size(value: &Value) -> R<usize> {
    let mut count = Count(0);
    serde_json::to_writer(&mut count, value).map_err(|_| (13, 2))?;
    Ok(count.0)
}

fn previous(input: &Value) -> R<(u8, Vec<u8>)> {
    let [_, code, shape, length, tag, raw, flag] = input.as_array().ok_or((27, 2))?.as_slice()
    else {
        return Err((27, 2));
    };
    let op = code
        .as_u64()
        .and_then(|v| u8::try_from(v).ok())
        .ok_or((27, 2))?;
    let raw = raw.as_str().ok_or((27, 2))?;
    if flag != false
        || !(2 * HEAD..=2 * MAX_FRAME).contains(&raw.len())
        || !raw.len().is_multiple_of(2)
        || *length != raw.len() / 2
        || !post::lower_hex(raw)
    {
        return Err((27, 2));
    }
    let frame = hex::decode(raw).map_err(|_| (27, 2))?;
    let seal = post::revision(tag)?;
    let plan = match op {
        126 => {
            let sweep = sweep::Sweep::open(&frame, &seal)?;
            let pin = json!(hex::encode(sweep.revision()));
            let cap = json!(sweep.limit());
            if sweep::compile(&pin, &shape[0], &cap)? != *input {
                return Err((31, 2));
            }
            return Ok((op, runs::directory(&json!([shape[0]]))?));
        }
        127 => Batch::open(&frame, &seal)?,
        130 => runs::direct(&frame, &seal)?,
        _ => return Err((27, 2)),
    };
    if shape != &json!([plan.rows(), plan.bounds(), plan.cost(), plan.limit()]) {
        return Err((31, 2));
    }
    let body = &frame[HEAD..];
    let tokens = if op == 127 {
        runs::encode(body).collect()
    } else {
        body.to_vec()
    };
    Ok((op, tokens))
}

pub(in crate::book) fn compile(input: &Value, limit: &Value) -> R<Value> {
    let budget = limit.as_u64().ok_or((27, 3))?;
    let (origin, tokens) = if input[0] == 64 {
        previous(input)?
    } else {
        (0, runs::directory(input)?)
    };
    let tape = runs::Tape::program(&tokens)?;
    let before = size(input)?;
    let plan = solver::Plan::solve(tape.ranges());
    if origin == 0 && plan.bytes > before {
        return Err((31, 2));
    }
    let id = hex::encode(
        Sha256::new()
            .chain_update(b"zyme.phase.ranges.1\0")
            .chain_update(&tokens)
            .finalize(),
    );
    let compact = if plan.bytes as u64 <= budget {
        let compact = plan.emit(tape.ranges())?;
        if size(&compact)? != plan.bytes || runs::directory(&compact)? != tokens {
            return Err((31, 2));
        }
        Some(compact)
    } else {
        None
    };
    Ok(json!([
        64,
        OP,
        [origin, tape.count, plan.groups, before, plan.bytes],
        id,
        compact,
        false
    ]))
}
