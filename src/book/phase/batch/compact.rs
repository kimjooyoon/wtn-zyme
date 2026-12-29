use super::{Batch, HEAD, MAX_FRAME, R, Value, json, post, runs, sweep};
use sha2::{Digest, Sha256};
use std::io;
pub(in crate::book) mod patch;
pub(in crate::book) mod refresh;
pub(super) use refresh::previous;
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
    ].into_iter().chain(patch::templates()).chain(super::snapshot::templates()).chain(std::iter::once(refresh::template()))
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

fn source(input: &Value) -> R<(u8, Vec<u8>)> {
    if patch::typed(input) {
        return Ok((patch::OP, patch::open(input)?));
    }
    if input[0] == 64 {
        previous(input)
    } else {
        Ok((0, runs::directory(input)?))
    }
}

fn identity(tokens: &[u8]) -> String {
    hex::encode(
        Sha256::new()
            .chain_update(b"zyme.phase.ranges.1\0")
            .chain_update(tokens)
            .finalize(),
    )
}

pub(in crate::book) fn compile(input: &Value, limit: &Value) -> R<Value> {
    let budget = limit.as_u64().ok_or((27, 3))?;
    let (origin, tokens) = source(input)?;
    let tape = runs::Tape::program(&tokens)?;
    let before = size(input)?;
    let (groups, bytes, compact) = solver::minimize(&tape, budget)?;
    if origin == 0 && bytes > before {
        return Err((31, 2));
    }
    if let Some(output) = &compact
        && (size(output)? != bytes || runs::directory(output)? != tokens)
    {
        return Err((31, 2));
    }
    let id = identity(&tokens);
    Ok(json!([
        64,
        OP,
        [origin, tape.count, groups, before, bytes],
        id,
        compact,
        false
    ]))
}
