use super::{HEAD, MAX_FRAME, R, Value, WIDTH, compact, json, post, runs, sweep};
use std::io::BufRead;
mod scan;
pub use scan::MAX_INPUT;
#[cfg(test)]
mod tests;
pub const OP: u8 = 138;

pub struct Compiled {
    source: [u8; 32],
    size: usize,
    rows: usize,
    positions: usize,
    quote: Value,
}

fn check(raw: &scan::Scan, quote: &Value) -> R<()> {
    let (_, tokens) = compact::previous(quote)?;
    if !runs::Tape::program(&tokens)?
        .ranges()
        .eq(super::ranges(raw.source()))
    {
        return Err((31, 0));
    }
    let frame = hex::decode(quote[5].as_str().ok_or((31, 0))?).map_err(|_| (31, 0))?;
    let limit = if quote[1] == 126 { 44 } else { 34 };
    if frame[2..34] != raw.source()[2..34] || frame[limit..limit + 4] != raw.source()[34..HEAD] {
        return Err((31, 0));
    }
    Ok(())
}

pub fn compile(pin: &[u8; 32], input: impl BufRead, limit: usize) -> R<Compiled> {
    if !(1..=sweep::MAX_REPLY).contains(&limit) {
        return Err((27, 4));
    }
    let raw = scan::Scan::parse(input, pin, limit as u32)?;
    let plan = super::select(*pin, raw.source().to_vec(), Some(limit as u32))?;
    let quote = super::quote(plan, limit as u32, true);
    check(&raw, &quote)?;
    Ok(Compiled {
        source: raw.digest,
        size: raw.size,
        rows: raw.n,
        positions: raw.positions,
        quote,
    })
}

impl Compiled {
    pub fn receipt(mut self, cap: u64) -> Value {
        if self.quote[5].as_str().is_some_and(|b| b.len() as u64 > cap) {
            self.quote[5] = Value::Null;
        }
        json!([
            64,
            OP,
            [self.size, self.rows, self.positions],
            hex::encode(self.source),
            self.quote,
            false
        ])
    }
    pub fn release(self, approved: &[u8; 32]) -> R<(u8, String, Vec<u8>)> {
        if *approved != self.source {
            return Err((31, 0));
        }
        let v = self.quote;
        let op = v[1]
            .as_u64()
            .and_then(|n| u8::try_from(n).ok())
            .ok_or((31, 0))?;
        let tag = v[4].as_str().ok_or((31, 0))?.to_owned();
        let frame = hex::decode(v[5].as_str().ok_or((31, 0))?).map_err(|_| (31, 0))?;
        Ok((op, tag, frame))
    }
}

pub fn request(revision: &Value, input: impl BufRead, reply: &Value, cap: &Value) -> R<Value> {
    let pin = post::revision(revision)?;
    let limit = reply
        .as_u64()
        .and_then(|v| usize::try_from(v).ok())
        .ok_or((27, 4))?;
    let cap = cap.as_u64().ok_or((27, 5))?;
    Ok(compile(&pin, input, limit)?.receipt(cap))
}

pub(in crate::book) fn inline(
    revision: &Value,
    text: &Value,
    reply: &Value,
    cap: &Value,
) -> R<Value> {
    request(
        revision,
        text.as_str().ok_or((27, 3))?.as_bytes(),
        reply,
        cap,
    )
}

pub(super) fn templates() -> impl Iterator<Item = Value> {
    let import = json!([64,OP,{"1":[0]},{"1":[1]},{"1":[2]},2*MAX_FRAME]);
    [
        json!(["phase_ingest",["revision","phase_counts_lf","reply_B","max_hex_B"],
          [1,4,[[64,OP,{"1":[0]},{"1":[1]},{"1":[2]},{"1":[3]}]],[{"0":[0]}]]]),
        json!(["phase_ingest_min",["revision","phase_counts_lf","reply_B","ranges_B"],
          [1,4,[import,[64,133,{"0":[0,4]},{"1":[3]}]],[{"0":[0,2]},{"0":[0,3]},{"0":[1]}]]]),
    ]
    .into_iter()
}
