use super::*;

pub fn divergence(committed: &[u8], replay: &[u8]) -> Option<usize> {
    if committed == replay {
        return None;
    }
    Some(
        committed
            .iter()
            .zip(replay)
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| committed.len().min(replay.len())),
    )
}

fn images(v: &Value) -> Option<Value> {
    let [expected, a, b] = v.as_array()?.as_slice() else {
        return None;
    };
    let decode = |v: &Value| {
        let text = v.as_str()?;
        if text.len() > 131072 || !text.len().is_multiple_of(2) {
            return None;
        }
        hex::decode(text).ok()
    };
    let base = decode(expected)?;
    let mut hit = None;
    for (i, entry) in [a, b].into_iter().enumerate() {
        if let Some(at) = divergence(&base, &decode(entry)?) {
            hit = Some(hit.map_or((at, i), |p| std::cmp::min(p, (at, i))));
        }
    }
    Some(json!(hit.map(|(at, i)| [i, at])))
}

pub(super) fn fence(
    review: Option<Review<'_>>,
    ticket: &Value,
    obs: &Value,
    frames: &Value,
) -> Value {
    let diff = images(frames);
    let mut result = decision(review.and_then(|r| {
        if diff.as_ref().is_some_and(Value::is_null) {
            r.resume(ticket, obs)
        } else {
            None
        }
    }));
    result["divergence"] = diff.unwrap_or_else(|| json!("invalid"));
    result
}

pub(super) fn split(status: &Value, response: &Value) -> Value {
    let mut diagnostics = Vec::new();
    if !response.is_object() {
        diagnostics.push("invalid");
    } else {
        for key in ["earnings_error", "next_error"] {
            if response.get(key).is_some() {
                diagnostics.push(key);
            }
        }
    }
    json!({"payment":status,"diagnostics":diagnostics,"dispatch":false,"retry":false})
}

pub(super) fn replay(status: &Value, ticket: &Value, anchor: &Value, prior: &Value) -> Value {
    let mut output = json!({"reported":"unknown","record":null,"dispatch":false,"retry":false,"authority":false});
    if status["reported"] != "paid"
        || status["authority"] != false
        || status["retry"] != false
        || status["dispatch"] != false
        || status["paid"].as_u64().is_none_or(|n| n == 0)
        || status["orders"] != status["paid"]
        || status["orders"] != ticket[3]
    {
        return output;
    }
    let record = crate::library::hash(&json!(["zyme.confirmed.1", ticket, anchor, status]));
    if prior.is_null() || prior.as_str() == Some(record.as_str()) {
        output["record"] = json!(record);
        output["reported"] = json!("paid");
    }
    output
}
