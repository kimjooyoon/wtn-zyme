use super::{Context, R, Value, array, json, reference};
use crate::{grants, recovery, tranche};
use std::{collections::HashMap, io::Cursor};

const BYTES: usize = 1 << 18;

fn encode(value: &Value, scratch: &mut [u8]) -> R<usize> {
    let mut cursor = Cursor::new(scratch);
    serde_json::to_writer(&mut cursor, value).map_err(|_| (4, 0))?;
    Ok(cursor.position() as usize)
}

fn group(rows: &[Value], scratch: &mut [u8], copies: &mut [usize]) -> R<Vec<(usize, usize)>> {
    let mut free = &mut scratch[..BYTES - rows.len() - 1];
    let mut seen = HashMap::<&[u8], usize>::with_capacity(rows.len());
    let mut duplicates = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let len = encode(row, free).map_err(|(code, _)| (code, i))?;
        let (key, rest) = free.split_at_mut(len);
        free = rest;
        let first = *seen.entry(key).or_insert(i);
        copies[first] += 1;
        if i != first {
            duplicates.push((i, first));
        }
    }
    Ok(duplicates)
}

fn run(row: &Value) -> R<Value> {
    let [key, params] = array(row, 0)? else {
        return Err((27, 0));
    };
    let name = key.as_str().ok_or((27, 0))?;
    let args = array(params, 1)?;
    if args.len() > 16 {
        return Err((27, 1));
    }
    for arg in args {
        if reference(arg, "2")?.is_some() {
            return Err((36, 0));
        }
    }
    if recovery::STEPS.iter().any(|step| step.name == name) {
        let (data, _, _) = Context::default().execute_task(1, key, params, &[])?;
        return Ok(Value::Array(data));
    }
    let args: Vec<_> = args.iter().collect();
    let value = match grants::STEPS.iter().find(|step| step.name == name) {
        Some(step) => grants::run(step, &args)?,
        None => tranche::execute(key, &args).ok_or((36, 0))??,
    };
    Ok(Value::Array(vec![value]))
}

pub(crate) fn bundle(rows: &Value) -> R<Value> {
    let rows = array(rows, 1)?;
    if !(1..=512).contains(&rows.len()) {
        return Err((4, 1));
    }
    let mut scratch = vec![0; BYTES];
    let mut copies = vec![0; rows.len()];
    let duplicates = group(rows, &mut scratch, &mut copies)?;
    let mut reply = json!([71, rows.len() - duplicates.len(), []]);
    let mut left = BYTES - encode(&reply, &mut scratch)? - (rows.len() - 1);
    let mut output = vec![Value::Null; rows.len()];
    for (i, count) in copies.into_iter().enumerate() {
        if let Some(maximum) = left.checked_div(count) {
            let data = run(&rows[i]).map_err(|(code, _)| (code, i))?;
            let bytes = encode(&data, &mut scratch[..maximum]).map_err(|(code, _)| (code, i))?;
            left -= count * bytes;
            output[i] = data;
        }
    }
    for (dest, src) in duplicates {
        output[dest] = output[src].clone();
    }
    reply[2] = Value::Array(output);
    Ok(reply)
}
