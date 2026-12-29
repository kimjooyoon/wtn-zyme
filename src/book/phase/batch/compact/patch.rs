use super::{HEAD, MAX_FRAME, R, Value, identity, json, post, runs, source};
#[cfg(test)]
mod tests;

pub(in crate::book) const OP: u8 = 134;
const HEX: usize = (MAX_FRAME - HEAD) * 2;

pub(in crate::book::phase::batch) fn typed(input: &Value) -> bool {
    input[0] == 64 && input[1] == OP
}

pub(in crate::book::phase::batch) fn open(input: &Value) -> R<Vec<u8>> {
    let [base, op, shape, tag, body, flag] = input.as_array().ok_or((27, 2))?.as_slice() else {
        return Err((27, 2));
    };
    let raw = body.as_str().ok_or((27, 2))?;
    if base != 64
        || op != OP
        || flag != false
        || !(8..=HEX).contains(&raw.len())
        || !raw.len().is_multiple_of(8)
        || !post::lower_hex(raw)
    {
        return Err((27, 2));
    }
    let tokens = hex::decode(raw).map_err(|_| (27, 2))?;
    let tape = runs::Tape::program(&tokens)?;
    if shape != &json!([tape.count, tokens.len()]) || tag != &identity(&tokens) {
        return Err((31, 2));
    }
    Ok(tokens)
}

pub(in crate::book) fn compile(base: &Value, edits: &Value, cap: &Value) -> R<Value> {
    let cap = cap.as_u64().ok_or((27, 4))?;
    let (_, before) = source(base)?;
    let tokens = runs::splice(before, edits)?;
    let n = runs::Tape::program(&tokens)?.count;
    let raw = (cap >= 2 * tokens.len() as u64).then(|| hex::encode(&tokens));
    Ok(json!([
        64,
        OP,
        [n, tokens.len()],
        identity(&tokens),
        raw,
        false
    ]))
}

pub(super) fn templates() -> impl Iterator<Item = Value> {
    let patch = json!([64,OP,{"1":[0]},{"1":[1]},HEX]);
    let read = json!([64,132,{"1":[2]},{"0":[0]},{"1":[3]}]);
    let quote = |k: usize| json!([64,131,{"1":[2]},{"1":[k]},{"1":[k+1]},{"1":[k+2]},{"0":[0]},0]);
    [
        json!(["phase_patch",["source","edits","max_hex_B"],[1,3,[[64,OP,{"1":[0]},{"1":[1]},{"1":[2]}]],[{"0":[0]}]]]),
        json!(["phase_read_patch",["source","edits","revision","reply_B"],[1,4,[patch,read],[{"0":[1]}]]]),
        json!(["phase_quote_patch",["source","edits","pre_revision","key45","src2","params"],[1,6,[patch,quote(3)],[{"0":[1]}]]]),
        json!(["phase_pair_patch",["source","edits","pre_revision","reply_B","key45","src2","params"],
            [1,7,[patch,read,quote(4)],[{"0":[1]},{"0":[2]}]]])
    ].into_iter()
}
