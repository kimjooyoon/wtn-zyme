use super::schema;
use crate::{Result, Value, json};
use std::collections::{BTreeMap, BTreeSet};

const FRAME_KEY: &str = "io.github.kimjooyoon/trialFrames";

fn paired(request: &Value, reply: &Value) -> bool {
    request["jsonrpc"] == "2.0"
        && reply["jsonrpc"] == "2.0"
        && request
            .get("id")
            .is_some_and(|id| !id.is_null() && id == &reply["id"])
}

fn lexical(id: &str, args: &Value) -> bool {
    match id {
        "lex/2.0" | "lex/2e0" => args["ref"].is_f64() && *args == json!({"op":"next","ref":2.0}),
        "lex/0.0" | "lex/0e0" => {
            args["capability"].is_f64()
                && *args == json!({"op":"feedback","ref":2,"verdict":"blocked","capability":0.0})
        }
        _ => false,
    }
}

fn number(s: &str, limit: usize) -> Option<usize> {
    let n = s.parse::<usize>().ok()?;
    (n < limit && n.to_string() == s).then_some(n)
}

fn matches_call(id: &str, args: &Value) -> bool {
    match id {
        "ok/trial" | "ok/choice" | "ok/tally" => args["op"] == id[3..],
        "ok/next" | "live" => *args == json!({"op":"next","ref":2}),
        "after" | "end" | "last" => args["op"] == "tally",
        "stale" => *args == json!({"op":"next","ref":u32::MAX}),
        _ => {
            let Some((kind, suffix)) = id.split_once('/') else {
                return false;
            };
            match kind {
                "bad" => number(suffix, 369).is_some(),
                "neg" => number(suffix, 17).is_some(),
                "lex" => lexical(id, args),
                "choice" | "next" | "ok" | "done" => {
                    let Some(i) = number(suffix, 27) else {
                        return false;
                    };
                    let target = 7 + 4 * i;
                    match kind {
                        "choice" => args["op"] == "choice",
                        "ok" => args["op"] == "feedback" && args["ref"] == target,
                        _ => args["op"] == "next" && args["ref"] == target,
                    }
                }
                _ => false,
            }
        }
    }
}

fn value(reply: &Value, stale: bool) -> Result<Value> {
    let result = &reply["result"];
    if reply.get("error").is_some() || result["isError"] != stale {
        return Err("trial_result".into());
    }
    let content = result["content"].as_array().ok_or("trial_content")?;
    let [text] = content.as_slice() else {
        return Err("trial_content_count".into());
    };
    if text["type"] != "text" {
        return Err("trial_content_type".into());
    }
    let body: Value = serde_json::from_str(text["text"].as_str().ok_or("trial_text")?)?;
    if stale {
        if body["fault"] != "reference" || body["next"] != json!({"op":"trial"}) {
            return Err("trial_stale".into());
        }
    } else if body["ref"].as_u64().unwrap_or(0) == 0 || body.get("fault").is_some() {
        return Err("trial_reference".into());
    }
    Ok(body)
}

fn denied(reply: &Value) -> bool {
    reply.get("result").is_none() && reply["error"]["code"] == -32602
}

fn grid_key(args: &Value) -> Result<Vec<u8>> {
    let fields = args.as_object().ok_or("trial_grid_fields")?;
    if !fields.contains_key("op")
        || !fields.iter().all(|(field, value)| match field.as_str() {
            "op" | "verdict" => value.is_string(),
            "ref" | "capability" => value.is_u64(),
            _ => false,
        })
    {
        return Err("trial_grid_domain".into());
    }
    let mut normalized = args.clone();
    if let Some(r) = normalized.get_mut("ref") {
        *r = json!(2);
    }
    Ok(serde_json::to_vec(&normalized)?)
}

fn session(values: &BTreeMap<&str, Value>) -> Result<u64> {
    let after = values.get("after").ok_or("trial_after")?;
    let live = values.get("live").ok_or("trial_live")?;
    let end = values.get("end").ok_or("trial_end")?;
    let tally = &end["data"][0];
    if !values.contains_key("ok/trial")
        || after["ref"] != 5
        || !after["data"].is_array()
        || after["data"] != values.get("ok/tally").ok_or("trial_tally")?["data"]
        || live["data"] != values.get("ok/next").ok_or("trial_next")?["data"]
        || live["data"][0][0] != "feedback"
        || end["data"] != values.get("last").ok_or("trial_last")?["data"]
        || tally[2] != 27
        || tally[3] != 3
    {
        return Err("trial_session".into());
    }
    tally[3].as_u64().ok_or_else(|| "trial_verdict".into())
}

fn outcome(
    args: &Value,
    accepted: &Value,
    done: &Value,
    labels: &BTreeMap<u64, &Value>,
) -> Result<()> {
    let cap = args["capability"].as_u64().ok_or("trial_capability")?;
    let target = &args["ref"];
    let completion = if cap == 0 {
        json!([["done", target]])
    } else {
        let item = labels.get(&cap).ok_or("trial_label")?;
        json!([["done", target, item]])
    };
    if *accepted != json!([[if cap == 0 { 2 } else { 1 }, "choice", args["verdict"], cap]])
        || *done != completion
    {
        return Err("trial_outcome".into());
    }
    Ok(())
}

fn feedback(calls: &[Value], values: &BTreeMap<&str, Value>, properties: &Value) -> Result<()> {
    let live = values.get("live").ok_or("trial_live")?;
    let menu = &live["data"][0][3];
    let verdicts = &properties["verdict"]["enum"];
    let caps = properties["capability"]["enum"]
        .as_array()
        .ok_or("trial_caps")?;
    let items = menu.as_array().ok_or("trial_menu")?;
    let advertised = caps.iter().filter(|cap| **cap != 0);
    if !items.iter().map(|item| &item[0]).eq(advertised) {
        return Err("trial_menu_order".into());
    }
    let mut labels = BTreeMap::new();
    let mut names = BTreeSet::new();
    for item in items {
        let cap = item[0].as_u64().ok_or("trial_capability")?;
        let name = item[1].as_str().ok_or("trial_name")?;
        if item.as_array().is_none_or(|pair| pair.len() != 2)
            || cap == 0
            || labels.insert(cap, item).is_some()
            || name.is_empty()
            || !names.insert(name)
        {
            return Err("trial_menu_item".into());
        }
    }
    if labels.len() != 8
        || caps.len() != 9
        || !caps.contains(&json!(0))
        || verdicts.as_array().is_none_or(|v| v.len() != 3)
        || live["ref"] != 6
        || live["data"] != json!([["feedback", 2, verdicts, menu, [0, "none", 2]]])
    {
        return Err("trial_feedback_menu".into());
    }
    let cases = calls.get(396..504).ok_or("trial_feedback_calls")?;
    for (i, batch) in cases.as_chunks::<4>().0.iter().enumerate() {
        let target = 7 + 4 * i;
        let mut rows = Vec::with_capacity(4);
        for (j, kind) in ["choice", "next", "ok", "done"].iter().enumerate() {
            let id = format!("{kind}/{i}");
            let body = values.get(id.as_str()).ok_or("trial_step")?;
            let data = &body["data"];
            if batch[j]["id"] != id
                || body["ref"] != target + j
                || body["n"] != data.as_array().ok_or("trial_step_data")?.len()
            {
                return Err("trial_step_order".into());
            }
            rows.push(data);
        }
        if rows[0][0][0] != "verified"
            || *rows[1] != json!([["feedback", target, verdicts, menu, [0, "none", 2]]])
        {
            return Err("trial_feedback_prompt".into());
        }
        outcome(&batch[2]["params"]["arguments"], rows[2], rows[3], &labels)?;
    }
    Ok(())
}

pub(super) fn check(protocol: &str, requests: &[Value], replies: &[Value]) -> Result<Value> {
    let [init, notice, list, calls @ ..] = requests else {
        return Err("trial_requests".into());
    };
    let [hello, listing, answers @ ..] = replies else {
        return Err("trial_replies".into());
    };
    if calls.len() != 507
        || answers.len() != calls.len()
        || !paired(init, hello)
        || init["id"] != 0
        || init["method"] != "initialize"
        || init["params"]["protocolVersion"] != protocol
        || hello["result"]["protocolVersion"] != protocol
        || hello.get("error").is_some()
        || notice["jsonrpc"] != "2.0"
        || notice["method"] != "notifications/initialized"
        || notice.get("id").is_some()
        || !paired(list, listing)
        || list["id"] != 1
        || list["method"] != "tools/list"
        || listing.get("error").is_some()
    {
        return Err("trial_handshake".into());
    }
    let (schema_bytes, list_bytes) = schema::inspect(listing)?;
    let tool = &listing["result"]["tools"][0];
    let schema = &tool["inputSchema"];
    let meta = &tool["_meta"];
    let extra = serde_json::to_vec(meta)?.len() + r#","_meta":"#.len();
    if extra != 60
        || meta[FRAME_KEY] != json!([1, 8192, 65536])
        || !schema::permits(schema, &schema["default"])
    {
        return Err("trial_metadata".into());
    }

    let mut seen = BTreeSet::new();
    let mut grid = BTreeSet::new();
    let mut counts = BTreeMap::new();
    let mut values = BTreeMap::new();
    for (req, reply) in calls.iter().zip(answers) {
        let id = req["id"].as_str().ok_or("trial_id")?;
        let args = &req["params"]["arguments"];
        if !paired(req, reply)
            || !seen.insert(id)
            || req["method"] != "tools/call"
            || req["params"]["name"] != "zyme_trial"
            || !args.is_object()
            || !matches_call(id, args)
        {
            return Err("trial_call".into());
        }
        let kind = id.split_once('/').map_or(id, |(prefix, _)| prefix);
        *counts.entry(kind).or_insert(0usize) += 1;
        if matches!(kind, "ok" | "bad") && !grid.insert(grid_key(args)?) {
            return Err("trial_grid_duplicate".into());
        }
        let invalid = matches!(kind, "bad" | "neg");
        if schema::permits(schema, args) == invalid {
            return Err(format!("trial_permits/{id}").into());
        }
        if invalid || kind == "lex" {
            if !denied(reply) {
                return Err(format!("trial_denial/{id}").into());
            }
        } else {
            let body = value(reply, id == "stale")?;
            values.insert(id, body);
        }
    }
    if grid.len() != 400
        || counts.get("ok") != Some(&31)
        || counts.get("bad") != Some(&369)
        || counts.get("neg") != Some(&17)
        || counts.get("lex") != Some(&4)
        || counts.get("stale") != Some(&1)
    {
        return Err("trial_coverage".into());
    }
    let verdict_only = session(&values)?;
    feedback(calls, &values, &schema["properties"])?;
    Ok(json!({
        "protocol":protocol,"accepted":counts["ok"],"rejected":counts["bad"],
        "negative":counts["neg"],"lexical":counts["lex"],"session":counts["stale"],
        "verdict_only":verdict_only,"schema_B":schema_bytes,"list_B":list_bytes,
        "live":{"extra_B":extra,"extra_calls":0,"tag":meta[FRAME_KEY]}
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swapped_capabilities_keep_the_tally_but_fail_the_request() {
        let a = json!([55, "rank"]);
        let b = json!([43, "packed_ledger"]);
        let labels = BTreeMap::from([(55, &a), (43, &b)]);
        for (target, expected, other) in [(7, &a, &b), (11, &b, &a)] {
            let args =
                json!({"op":"feedback","ref":target,"verdict":"partial","capability":expected[0]});
            let accepted = json!([[1, "choice", "partial", expected[0]]]);
            let done = json!([["done", target, expected]]);
            assert!(outcome(&args, &accepted, &done, &labels).is_ok());
            let swapped = json!([[1, "choice", "partial", other[0]]]);
            let wrong = json!([["done", target, other]]);
            assert!(outcome(&args, &swapped, &wrong, &labels).is_err());
            let renamed = json!([["done", target, [expected[0], other[1]]]]);
            assert!(outcome(&args, &accepted, &renamed, &labels).is_err());
        }
    }

    #[test]
    fn lexical_controls_require_numeric_floats_and_parameter_errors() -> Result<()> {
        for literal in ["2.0", "2e0", "0.0", "0e0"] {
            let number: Value = serde_json::from_str(literal)?;
            let (mut args, field) = if literal.starts_with('2') {
                (json!({"op":"next","ref":2}), "ref")
            } else {
                (
                    json!({"op":"feedback","ref":2,"verdict":"blocked","capability":0}),
                    "capability",
                )
            };
            let id = format!("lex/{literal}");
            assert!(!matches_call(&id, &args));
            args[field] = number;
            assert!(matches_call(&id, &args));
        }
        let mut reply = json!({"error":{"code":-32602}});
        assert!(denied(&reply));
        reply["error"]["code"] = json!(-32600);
        assert!(!denied(&reply));
        Ok(())
    }

    #[test]
    fn stale_is_a_tool_fault_with_a_specific_continuation() {
        let request = json!({"jsonrpc":"2.0","id":"stale"});
        let mut body = json!({"fault":"reference","next":{"op":"trial"}});
        let mut reply = json!({"jsonrpc":"2.0","id":"stale","result":{
            "isError":true,"content":[{"type":"text","text":body.to_string()}]
        }});
        assert!(paired(&request, &reply));
        assert!(value(&reply, true).is_ok());
        assert!(value(&reply, false).is_err());
        body["next"]["op"] = json!("choice");
        reply["result"]["content"][0]["text"] = Value::String(body.to_string());
        assert!(value(&reply, true).is_err());
        reply["id"] = json!("last");
        assert!(!paired(&request, &reply));
    }

    #[test]
    fn normalize_grid_references_but_preserve_session_state() -> Result<()> {
        let args = json!({"op":"feedback","ref":7,"verdict":"blocked","capability":0});
        let mut other = args.clone();
        other["ref"] = json!(11);
        assert_eq!(grid_key(&args)?, grid_key(&other)?);
        let first = json!({"ref":4,"data":[["session",null,0,0]]});
        let next = json!({"ref":3,"data":[["feedback",2]]});
        let end = json!({"data":[["session",null,27,3]]});
        let mut values = BTreeMap::from([
            ("ok/trial", json!({"ref":1})),
            ("ok/tally", first.clone()),
            ("ok/next", next.clone()),
            ("after", json!({"ref":5,"data":first["data"]})),
            ("live", next),
            ("end", end.clone()),
            ("last", end),
        ]);
        assert_eq!(session(&values)?, 3);
        for name in ["after", "live", "last"] {
            let mut changed = values.clone();
            changed.get_mut(name).unwrap()["data"][0][1] = json!(9);
            assert!(session(&changed).is_err());
        }
        values.get_mut("after").unwrap()["ref"] = json!(6);
        assert!(session(&values).is_err());
        Ok(())
    }
}
