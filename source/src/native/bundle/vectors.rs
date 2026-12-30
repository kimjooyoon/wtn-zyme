use super::{Result, TASKS, replies};
use serde_json::{Value, json};
use std::collections::BTreeSet;

fn wrapped(preview: Value) -> Value {
    json!([{"authority":"none","dispatch":false,"preview":preview}])
}

fn word(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

pub(super) fn coverage(c: &[Value]) -> Result<()> {
    if c.len() != TASKS || c[4][4].as_array().is_none_or(|a| a.len() != 4) {
        return Err("fixture_coverage".into());
    }
    ranked(c)
}

pub(super) fn ranked(c: &[Value]) -> Result<()> {
    if !(110..=2047).contains(&c.len()) {
        return Err("fixture_ranks".into());
    }
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    for (i, v) in c.iter().enumerate() {
        let id = v[1].as_str().ok_or("fixture_id")?;
        let name = v[2].as_str().ok_or("fixture_name")?;
        if v.as_array().is_none_or(|a| a.len() != 5)
            || v[0] != i + 1
            || !id
                .strip_prefix("wtn-zyme#")
                .and_then(|s| s.split_once('.'))
                .is_some_and(|(a, b)| word(a) && word(b))
            || !word(name)
            || name.len() > 16
            || !name.as_bytes()[0].is_ascii_lowercase()
            || !ids.insert(id)
            || !names.insert(name)
            || !v[3].as_array().is_some_and(|a| (1..=10).contains(&a.len()))
            || v[4].as_array().is_none_or(Vec::is_empty)
            || (i >= 10 && v[4] != wrapped(v[4][0]["preview"].clone()))
        {
            return Err(format!("fixture_rank_{}", i + 1).into());
        }
    }
    Ok(())
}

fn display(v: &Value, rank: usize, width: usize) -> Result<Value> {
    let args = &v[3];
    let mut row = json!([v[2], [args[0], args[1], ["display", ""]]]);
    let pad = width
        .checked_sub(serde_json::to_vec(&row)?.len())
        .ok_or("display_width")?;
    row[1][2][1] = Value::String("x".repeat(pad));
    Ok(json!([
        rank,
        v[1],
        row[0],
        row[1],
        wrapped(json!([args[0], "original_read_needed"]))
    ]))
}

fn text_case(v: &Value, rank: usize, width: usize) -> Result<Value> {
    let empty = wrapped(json!(["text", ""]));
    let space = width
        .checked_sub(serde_json::to_vec(&empty)?.len())
        .ok_or("text_width")?;
    let text = "\0".repeat(space / 6) + &"a".repeat(space % 6);
    let args = json!([[text.as_bytes(), text.len(), true], "text"]);
    Ok(json!([
        rank,
        v[1],
        v[2],
        args,
        wrapped(json!(["text", text]))
    ]))
}

pub(super) fn expand(raw: &[u8]) -> Result<Vec<Value>> {
    let mut c = replies(raw)?;
    coverage(&c)?;
    let mut flight = c[150].clone();
    flight[0] = 221.into();
    *flight.pointer_mut("/3/0/2/1").ok_or("flight_input")? = 3.into();
    *flight
        .pointer_mut("/4/0/preview/2/1")
        .ok_or("flight_output")? = 12.into();
    c.extend([
        flight,
        display(&c[23], 222, 4095)?,
        display(&c[23], 223, 4094)?,
        text_case(&c[24], 224, 2047)?,
        text_case(&c[24], 225, 2039)?,
        text_case(&c[24], 226, 2040)?,
    ]);
    Ok(c)
}

pub(super) fn allowance(i: usize) -> usize {
    8192 + 4096 * i
}

pub(super) fn frame(bytes: &mut Vec<u8>, i: usize, args: Value) -> Result<()> {
    super::line(
        bytes,
        &json!([52,{"call":"task","args":args,"tokens":4096,"remaining":allowance(i)}]),
    )
}

pub(super) fn frames(bytes: &mut Vec<u8>, c: &[Value]) -> Result<()> {
    for (i, v) in c.iter().enumerate() {
        let mut args = v[3].as_array().ok_or("vector_args")?.clone();
        frame(bytes, i * 2, json!(["run", v[2], args]))?;
        args.push(Value::Null);
        frame(bytes, i * 2 + 1, json!(["run", v[2], args]))?;
    }
    Ok(())
}

pub(super) fn matches(reply: &Value, i: usize, expected: &Value) -> bool {
    let body = &reply[1];
    let upper = allowance(i) as u64;
    if reply.as_array().is_none_or(|a| a.len() != 2)
        || reply[0] != 52
        || body.as_object().is_none_or(|m| m.len() != 4)
        || !body["left"]
            .as_u64()
            .is_some_and(|n| (upper - 4096..upper).contains(&n))
    {
        return false;
    }
    if i.is_multiple_of(2) {
        body["ref"].as_u64().is_some_and(|n| n > 0)
            && expected
                .as_array()
                .is_some_and(|rows| body["n"] == rows.len())
            && &body["data"] == expected
    } else {
        body["at"] == 0 && body["fault"] == "shape" && body["next"] == json!({"q":"task"})
    }
}

pub(super) fn oracle(c: &[Value], probes: [&Value; 3], got: &[Value]) -> Result<()> {
    let external = json!([[64, [2, 2, 13, 19], [2, 2, [[17], [17, 2]]]]]);
    for (i, want) in [&c[26][4], &c[24][4], &external].into_iter().enumerate() {
        if probes[i][1]["ref"] != i + 1 || !matches(probes[i], 2 * i, want) {
            return Err("retained_task_controls".into());
        }
    }
    if got.len() != 2 * c.len() {
        return Err("vector_reply_count".into());
    }
    for (i, row) in got.iter().enumerate() {
        if !matches(row, i, &c[i / 2][4]) {
            return Err(format!("vector_reply_{}", i + 1).into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vector_mutations() {
        let data = wrapped(json!(3));
        let mut ok = json!([52,{"left":4096,"ref":1,"n":1,"data":data}]);
        assert!(matches(&ok, 0, &data));
        ok[1]["data"][0] = Value::Null;
        assert!(!matches(&ok, 0, &data));
        let mut bad = json!([52,{"left":12287,"at":0,"fault":"shape","next":{"q":"task"}}]);
        assert!(matches(&bad, 1, &data));
        assert!(!matches(&bad, 3, &data));
        bad[1]["fault"] = json!("other");
        assert!(!matches(&bad, 1, &data));
    }
}
