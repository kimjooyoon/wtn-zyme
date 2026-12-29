use super::*;
use crate::book::phase::batch;
#[cfg(test)]
mod tests;

pub(in crate::book) const OP: u8 = 139;
enum Checked<'a> {
    Sweep(&'a Value),
    Batch {
        bytes: Vec<u8>,
        rows: usize,
        bounds: [u16; 2],
        cost: [usize; 5],
        affine: Option<[i32; 4]>,
    },
}

fn verify(input: &Value, price_slide: bool) -> R<Checked<'_>> {
    let [family, code, shape, length, tag, raw, flag] = input.as_array().ok_or((27, 2))?.as_slice()
    else {
        return Err((27, 2));
    };
    let op = code
        .as_u64()
        .and_then(|v| u8::try_from(v).ok())
        .ok_or((27, 2))?;
    let raw = raw.as_str().ok_or((27, 2))?;
    if family != 64
        || flag != false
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
            return Ok(Checked::Sweep(&shape[0]));
        }
        127 => Batch::open(&frame, &seal)?,
        130 => runs::direct(&frame, &seal)?,
        _ => return Err((27, 2)),
    };
    type Shape = (usize, [u16; 2], [usize; 5], usize);
    let stated = <Shape as serde::Deserialize>::deserialize(shape).map_err(|_| (31, 2))?;
    if stated
        != (
            plan.rows(),
            plan.bounds(),
            plan.receipt_cost(),
            plan.limit(),
        )
    {
        return Err((31, 2));
    }

    let affine = if price_slide { plan.affine() } else { None };
    let (rows, bounds, cost, _) = stated;
    Ok(Checked::Batch {
        bytes: frame,
        rows,
        bounds,
        cost,
        affine,
    })
}

pub(in crate::book::phase::batch) fn previous(input: &Value) -> R<(u8, Vec<u8>)> {
    match verify(input, false)? {
        Checked::Sweep(spec) => Ok((126, runs::directory(&json!([spec]))?)),
        Checked::Batch { bytes, .. } => {
            let body = &bytes[HEAD..];
            let tokens = if bytes[0] == batch::OP {
                runs::encode(body).collect()
            } else {
                body.to_vec()
            };
            Ok((bytes[0], tokens))
        }
    }
}

pub(in crate::book) fn compile(input: &Value, pin: &Value, cap: &Value) -> R<Value> {
    let rev = post::revision(pin)?;
    let limit = cap
        .as_u64()
        .filter(|n| (1..=sweep::MAX_REPLY as u64).contains(n))
        .ok_or((27, 4))? as u32;
    let (mut bytes, rows, bounds, cost, affine) = match verify(input, true)? {
        Checked::Sweep(spec) => return runs::compile(pin, &json!([spec]), cap),
        Checked::Batch {
            bytes,
            rows,
            bounds,
            cost,
            affine,
        } => (bytes, rows, bounds, cost, affine),
    };
    if let Some(choice) = batch::slide(rev, affine, limit, cost)? {
        return Ok(batch::quote(choice, limit, true));
    }
    bytes[2..34].copy_from_slice(&rev);
    bytes[34..HEAD].copy_from_slice(&limit.to_le_bytes());
    if bytes[0] == runs::OP {
        return Ok(runs::quote(
            &bytes,
            runs::seal(&bytes),
            rows,
            bounds,
            cost,
            limit,
        ));
    }
    let seal = batch::seal(&bytes);
    Ok(batch::quote(
        batch::Selection::Union(bytes, seal, bounds, cost),
        limit,
        true,
    ))
}

pub(super) fn template() -> Value {
    json!(["phase_refresh",["receipt","revision","reply_B"],[1,3,[[64,OP,{"1":[0]},{"1":[1]},{"1":[2]}]],[{"0":[0]}]]])
}
