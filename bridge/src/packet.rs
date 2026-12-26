mod direct;
use super::{R, Revision};
use serde::Deserialize;
use serde_json::Value;
use wtn_zyme::{
    book::{Event, MAX_EVENTS},
    compile,
};

#[cfg_attr(test, derive(Debug, PartialEq))]
pub struct Request {
    pub mode: u8,
    pub expected: Option<Revision>,
    pub extended: bool,
    pub events: Vec<Event>,
}

fn rows(data: &Value) -> R<&[Value]> {
    let rows = data.as_array().ok_or((27, 1))?;
    if !(1..=MAX_EVENTS).contains(&rows.len()) {
        return Err((4, rows.len()));
    }
    Ok(rows)
}

fn raw(data: &Value) -> R<Vec<Event>> {
    rows(data)?
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let v = row.as_array().filter(|r| r.len() == 4).ok_or((27, i))?;
            let mut evt = [0; 4];
            for (item, value) in evt.iter_mut().zip(v) {
                *item = value.as_u64().ok_or((27, i))?;
            }
            Ok(evt)
        })
        .collect()
}

fn program(src: &Value, data: &Value) -> R<Vec<Event>> {
    let rows = rows(data)?;
    let code = src.as_array().ok_or((27, 2))?;
    if code.len() > wtn_zyme::LIMIT {
        return Err((4, code.len()));
    }
    let bytes: Vec<_> = code
        .iter()
        .enumerate()
        .map(|(i, b)| b.as_u64().and_then(|n| u8::try_from(n).ok()).ok_or((27, i)))
        .collect::<R<_>>()?;
    program_words(&bytes, rows.len(), |arity| {
        let mut inputs = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            let row = row.as_array().filter(|r| r.len() == arity).ok_or((25, i))?;
            for item in row {
                inputs.push(item.as_u64().ok_or((25, i))?);
            }
        }
        Ok(inputs)
    })
}

fn program_words(
    bytes: &[u8],
    count: usize,
    decode: impl FnOnce(usize) -> R<Vec<u64>>,
) -> R<Vec<Event>> {
    let plan = compile(bytes)?;
    let mut kernel = plan.kernel()?;
    kernel.check_events(count)?;
    let arity = plan.arity();
    let inputs = decode(arity)?;
    let mut output = vec![[0; 4]; count];
    if arity == 0 {
        output.fill(kernel.apply(&[])?.try_into().unwrap());
    } else {
        kernel.batch(&inputs, output.as_flattened_mut())?;
    }
    Ok(output)
}

impl Request {
    pub fn parse(frame: Value) -> R<Self> {
        let mut fields = frame.as_array().ok_or((27, 0))?.as_slice();
        let Some((first, tail)) = fields.split_first() else {
            return Err((27, 0));
        };
        let mode = match first.as_u64() {
            Some(m @ (0 | 1 | 3)) => m as u8,
            _ => return Err((12, 0)),
        };
        fields = tail;
        let expected = if mode == 0 {
            None
        } else {
            let Some((rev, rest)) = fields.split_first() else {
                return Err((27, 1));
            };
            fields = rest;
            Some(Revision::deserialize(rev).map_err(|_| (27, 1))?)
        };
        let (extended, events) = match fields {
            [] if mode == 0 => (false, vec![]),
            [v] => (false, raw(v)?),
            [ext, v] if ext == 8 => (true, raw(v)?),
            [code, v] => (false, program(code, v)?),
            _ => return Err((27, fields.len())),
        };
        Ok(Self {
            mode,
            expected,
            extended,
            events,
        })
    }
}
