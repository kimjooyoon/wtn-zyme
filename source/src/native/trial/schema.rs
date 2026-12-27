use crate::{Result, Value, json};

const OPS: [&str; 5] = ["trial", "choice", "next", "feedback", "tally"];

fn integer(value: &Value) -> Option<u64> {
    if let Some(n) = value.as_u64() {
        return Some(n);
    }
    let n = value.as_f64()?;
    (n.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&n)).then_some(n as u64)
}

fn property(rule: &Value, value: &Value) -> bool {
    if rule["type"] == "integer" {
        let (Some(min), Some(max), Some(n)) = (
            rule["minimum"].as_u64(),
            rule["maximum"].as_u64(),
            integer(value),
        ) else {
            return false;
        };
        return (min..=max).contains(&n);
    }
    let Some(choices) = rule["enum"].as_array() else {
        return false;
    };
    if value.is_string() {
        choices.contains(value)
    } else {
        integer(value).is_some_and(|n| choices.iter().any(|choice| choice.as_u64() == Some(n)))
    }
}

fn branch<'a>(mut schema: &'a Value, op: &str) -> Option<(&'a [Value], usize)> {
    for _ in 0..=OPS.len() {
        schema.as_object()?;
        if let Some(condition) = schema.get("if") {
            let key = condition["properties"]["op"]["const"].as_str()?;
            let yes = schema.get("then")?;
            let no = schema.get("else")?;
            if !yes.is_object() || !no.is_object() || !OPS.contains(&key) {
                return None;
            }
            schema = if op == key { yes } else { no };
            continue;
        }
        if schema.get("then").is_some() || schema.get("else").is_some() {
            return None;
        }
        let required = match schema.get("required") {
            Some(v) => v.as_array()?.as_slice(),
            None => &[],
        };
        let limit = match schema.get("maxProperties") {
            Some(v) => usize::try_from(v.as_u64()?).ok()?,
            None => 4,
        };
        return Some((required, limit));
    }
    None
}

pub(super) fn permits(schema: &Value, arguments: &Value) -> bool {
    let (Some(input), Some(op), Some(properties), Some(required)) = (
        arguments.as_object(),
        arguments["op"].as_str(),
        schema["properties"].as_object(),
        schema["required"].as_array(),
    ) else {
        return false;
    };
    let Some((more, limit)) = branch(schema, op) else {
        return false;
    };
    input.len() <= limit
        && required
            .iter()
            .chain(more)
            .all(|k| k.as_str().is_some_and(|s| input.contains_key(s)))
        && input
            .iter()
            .all(|(k, v)| properties.get(k).is_some_and(|p| property(p, v)))
}

fn surface(schema: &Value) -> bool {
    let fields = &schema["properties"];
    if schema["type"] != "object"
        || schema["additionalProperties"] != false
        || schema["required"] != json!(["op"])
        || schema["default"] != json!({"op":"trial"})
        || !permits(schema, &schema["default"])
        || fields.as_object().is_none_or(|m| m.len() != 4)
        || fields["op"]["enum"] != json!(OPS)
        || fields["ref"] != json!({"type":"integer","minimum":1,"maximum":u32::MAX})
        || fields["verdict"]["enum"]
            .as_array()
            .is_none_or(|a| a.is_empty() || !a.iter().all(Value::is_string))
        || fields["capability"]["enum"]
            .as_array()
            .is_none_or(|a| a.is_empty() || !a.iter().all(Value::is_u64))
    {
        return false;
    }
    OPS.into_iter().all(|op| {
        let Some((required, limit)) = branch(schema, op) else {
            return false;
        };
        let keys: &[&str] = match op {
            "next" => &["ref"],
            "feedback" => &["ref", "verdict", "capability"],
            _ => &[],
        };
        limit == keys.len() + 1
            && required.len() == keys.len()
            && keys.iter().all(|k| required.iter().any(|v| v == *k))
    })
}

pub(super) fn inspect(list: &Value) -> Result<(u64, u64)> {
    let Some([tool]) = list["result"]["tools"].as_array().map(Vec::as_slice) else {
        return Err("trial_tools".into());
    };
    let id = &list["id"];
    if list["jsonrpc"] != "2.0"
        || !(id.is_string() || id.is_u64() || id.is_i64())
        || list.get("error").is_some()
        || tool["name"] != "zyme_trial"
        || tool["_meta"] != json!({"io.github.kimjooyoon/trialFrames":[1,8192,65536]})
        || !surface(&tool["inputSchema"])
    {
        return Err("trial_schema".into());
    }
    let size = serde_json::to_vec(list)?.len();
    let mut base = list.clone();
    base["result"]["tools"][0]
        .as_object_mut()
        .ok_or("trial_tool")?
        .remove("_meta");
    if size.checked_sub(serde_json::to_vec(&base)?.len()) != Some(60) {
        return Err("trial_meta_size".into());
    }
    Ok((
        serde_json::to_vec(&tool["inputSchema"])?.len() as u64,
        size as u64,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply() -> Value {
        let schema = json!({
            "type":"object","additionalProperties":false,"required":["op"],"default":{"op":"trial"},
            "properties":{
                "op":{"enum":["trial","choice","next","feedback","tally"]},
                "ref":{"type":"integer","minimum":1,"maximum":4294967295_u64},
                "verdict":{"enum":["blocked","partial","useful"]},
                "capability":{"enum":[0,43,55,56,516,517,519,525,527]}
            },
            "if":{"properties":{"op":{"const":"feedback"}}},
            "then":{"required":["ref","verdict","capability"]},
            "else":{
                "if":{"properties":{"op":{"const":"next"}}},
                "then":{"required":["ref"],"maxProperties":2},
                "else":{"maxProperties":1}
            }
        });
        json!({"jsonrpc":"2.0","id":1,"result":{"tools":[{
            "name":"zyme_trial","description":"trial · local","inputSchema":schema,
            "_meta":{"io.github.kimjooyoon/trialFrames":[1,8192,65536]}
        }]}})
    }

    #[test]
    fn default_is_advisory_and_branches_only_allow_their_own_keys() {
        let mut s = reply()["result"]["tools"][0]["inputSchema"].clone();
        for op in ["trial", "choice", "tally"] {
            assert!(permits(&s, &json!({"op":op})));
            assert!(!permits(&s, &json!({"op":op,"ref":2})));
        }
        for input in [
            json!(null),
            json!([]),
            json!({}),
            json!({"op":"Trial"}),
            json!({"op":false}),
            json!({"op":"next"}),
            json!({"op":"next","ref":2,"verdict":"useful"}),
            json!({"op":"feedback","ref":2,"verdict":"partial"}),
            json!({"op":"feedback","ref":2,"verdict":"partial","capability":0,"extra":true}),
            json!({"op":"feedback","ref":2,"verdict":"partial","extra":0}),
            json!({"op":"feedback","ref":2,"verdict":"unknown","capability":0}),
        ] {
            assert!(!permits(&s, &input), "{input}");
        }
        s["default"] = json!({"op":"choice"});
        assert!(!permits(&s, &json!({})));
        assert!(permits(&s, &json!({"op":"trial"})));
    }

    #[test]
    fn schema_accepts_mathematical_integers_before_wire_spelling_checks() {
        let list = reply();
        let s = &list["result"]["tools"][0]["inputSchema"];
        let next = |v: Value| permits(s, &json!({"op":"next","ref":v}));
        let feedback = |v: Value| {
            permits(
                s,
                &json!({"op":"feedback","ref":2,"verdict":"blocked","capability":v}),
            )
        };
        for raw in ["1", "2.0", "2e0", "4294967295"] {
            assert!(next(raw.parse().unwrap()), "{raw}");
        }
        for raw in ["null", "0", "-1", "1.5", "4294967296", "true", "\"2\""] {
            assert!(!next(raw.parse().unwrap()), "{raw}");
        }
        for raw in ["0", "0.0", "0e0", "527"] {
            assert!(feedback(raw.parse().unwrap()), "{raw}");
        }
        for raw in ["null", "1", "43.5", "true", "\"0\""] {
            assert!(!feedback(raw.parse().unwrap()), "{raw}");
        }
    }

    #[test]
    fn permits_reads_the_supplied_bounds_enums_and_nested_branch() {
        let mut s = reply()["result"]["tools"][0]["inputSchema"].clone();
        s["properties"]["ref"]["minimum"] = json!(2);
        s["properties"]["ref"]["maximum"] = json!(3);
        assert!(!permits(&s, &json!({"op":"next","ref":1})));
        assert!(permits(&s, &json!({"op":"next","ref":3})));
        assert!(!permits(&s, &json!({"op":"next","ref":4})));
        s["else"]["then"]["required"] = json!(["verdict"]);
        s["properties"]["verdict"]["enum"] = json!(["partial"]);
        let input = json!({"op":"next","verdict":"partial"});
        assert!(permits(&s, &input));
        assert!(!permits(&s, &json!({"op":"next","ref":3})));
        assert!(!permits(&s, &json!({"op":"next","verdict":"blocked"})));
        s["else"]["then"]["maxProperties"] = json!(null);
        assert!(!permits(&s, &input));
        s["else"] = json!({"if":{}});
        assert!(!permits(&s, &input));
    }

    #[test]
    fn list_checks_one_tool_a_valid_schema_and_compact_utf8_lengths() {
        let list = reply();
        let tool = &list["result"]["tools"][0];
        assert_eq!(
            inspect(&list).unwrap(),
            (
                tool["inputSchema"].to_string().len() as u64,
                list.to_string().len() as u64
            )
        );
        for (path, replacement) in [
            ("/jsonrpc", json!("1.0")),
            ("/result/tools", json!([tool, tool])),
            ("/result/tools/0/name", json!("zyme")),
            (
                "/result/tools/0/_meta",
                json!({"io.github.kimjooyoon/trialFrames":[1,8193,65536]}),
            ),
        ] {
            let mut bad = list.clone();
            *bad.pointer_mut(path).unwrap() = replacement;
            assert!(inspect(&bad).is_err(), "{path}");
        }
        for (path, replacement) in [
            ("/default", json!({"op":"choice"})),
            ("/required", json!([])),
            ("/additionalProperties", json!(true)),
            ("/properties/op/enum/2", json!("skip")),
            ("/properties/ref/minimum", json!(0)),
            ("/properties/ref/maximum", json!(4294967296_u64)),
            ("/properties/verdict/enum", json!(null)),
            ("/properties/capability/enum/0", json!(false)),
            ("/if/properties/op/const", json!(null)),
            ("/then/required", json!(["ref", "verdict"])),
            ("/else/then/maxProperties", json!("2")),
            ("/else/else", json!(null)),
        ] {
            let mut bad = list.clone();
            *bad["result"]["tools"][0]["inputSchema"]
                .pointer_mut(path)
                .unwrap() = replacement;
            assert!(inspect(&bad).is_err(), "{path}");
        }
    }
}
