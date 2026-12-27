use super::{MAX_EVENTS, R, Value, json, post, program::MAX_FRAME, series};
use serde::Deserialize;

pub(super) fn review(draft: &Value, tag: &Value, grant: &Value) -> R<Value> {
    let Some([op, mode, header, writes, reads, need]) = draft.as_array().map(Vec::as_slice) else {
        return Err((27, 2));
    };
    if op != 64 || mode != 82 || tag != &header[3] || grant.is_null() {
        return Err((31, 0));
    }
    let review = post::preview(&json!(81), &header[2], writes, reads, grant)?;
    if &review[1] != header
        || &review[3] != need
        || need[1] != need[2]
        || reads != &json!([2, 1, [[need[1]]]])
    {
        return Err((31, 0));
    }
    if review[4] != 0 {
        return Err((18, 5));
    }
    Ok(review)
}

pub(super) fn plan(rev: &Value, actor: &Value, pairs: &Value) -> R<Value> {
    synthesize(
        rev,
        u16::deserialize(actor).map_err(|_| (27, 3))?,
        &terms(pairs)?,
    )
}

pub(super) fn terms(pairs: &Value) -> R<Vec<(u16, u32)>> {
    let rows = pairs.as_array().ok_or((27, 4))?;
    if !(1..=MAX_EVENTS).contains(&rows.len()) {
        return Err((4, 4));
    }
    rows.iter()
        .enumerate()
        .map(|(i, v)| <(u16, u32)>::deserialize(v).map_err(|_| (27, i)))
        .collect()
}

pub fn synthesize(rev: &Value, actor: u16, terms: &[(u16, u32)]) -> R<Value> {
    let event =
        |&(id, bond): &(u16, u32), _| Ok([8, u64::from(actor), u64::from(id), u64::from(bond)]);
    let (plain, program) = series::fit(terms, true, event)?;
    let writes = if let Some(mut compact) = program {
        compact[2].take()
    } else {
        if plain > MAX_FRAME {
            return Err((4, 0));
        }
        let rows = terms
            .iter()
            .enumerate()
            .map(|(i, pair)| event(pair, i))
            .collect::<R<Vec<_>>>()?;
        json!([3, rows.len(), [], rows])
    };
    let reads = json!([2, 1, [[actor]]]);
    let mut review = post::preview(&json!(81), rev, &writes, &reads, &Value::Null)?;
    Ok(Value::Array(vec![
        json!(64),
        json!(82),
        review[1].take(),
        writes,
        reads,
        review[3].take(),
    ]))
}
