use super::*;

type Replies<'a> = std::collections::BTreeMap<&'a str, &'a Value>;

fn results<'a>(version: &str, requests: &[Value], answers: &'a [Value]) -> R<Replies<'a>> {
    if !PROTOCOLS.contains(&version) {
        return Err("protocol");
    }
    let mut replies = Replies::new();
    let mut answers = answers.iter();
    for request in requests {
        let Some(expected) = request.as_object().ok_or("RPC request")?.get("id") else {
            continue;
        };
        let answer = answers.next().ok_or("RPC order")?;
        let id = answer["id"].as_str().ok_or("RPC order")?;
        if expected != id {
            return Err("RPC order");
        }
        let result = &answer["result"];
        let complete = if version == "2026-07-28" {
            result["resultType"] == "complete"
        } else {
            result["resultType"].is_null()
        };
        if answer["jsonrpc"] != "2.0"
            || !answer["error"].is_null()
            || !result.is_object()
            || !complete
        {
            return Err("RPC envelope");
        }
        if replies.insert(id, result).is_some() {
            return Err("RPC order");
        }
    }
    if answers.next().is_some() {
        return Err("RPC order");
    }
    match replies.remove("init") {
        Some(init) if version == "2025-11-25" && init["protocolVersion"] == version => {}
        None if version == "2026-07-28" => {}
        _ => return Err("protocol"),
    }
    let stale = replies.remove("stale").ok_or("stale revision")?;
    if stale["isError"] != true
        || !stale["structuredContent"].is_null()
        || !stale["content"][0]["text"]
            .as_str()
            .is_some_and(|text| text.contains("ledger_changed"))
    {
        return Err("stale revision");
    }
    for reply in replies.values_mut() {
        let result = *reply;
        let body = &result["structuredContent"];
        let [content] = result["content"]
            .as_array()
            .ok_or("structured replies")?
            .as_slice()
        else {
            return Err("structured replies");
        };
        let text = content["text"].as_str().ok_or("structured replies")?;
        if !body.is_object()
            || (result["isError"] == true) != (body["refusal"] == "not_paid")
            || content["type"] != "text"
            || text.len() != super::width(body)
            || serde_json::from_str::<Value>(text).map_err(|_| "structured replies")? != *body
        {
            return Err("structured replies");
        }
        *reply = body;
    }
    Ok(replies)
}

fn denial(row: &Value) -> Value {
    json!({"withheld":"not_paid","bytes":row["size"],"sha256":row["sha"]})
}

fn literal(row: &Value, exact: bool) -> Value {
    if row["binary"] != true {
        row["text"].clone()
    } else if exact {
        json!({"hex":row["hex"]})
    } else {
        row["hex"].clone()
    }
}

fn indexed(rows: &[Value], exact: bool) -> Value {
    let mut anchors = std::collections::BTreeMap::new();
    let mut items = Vec::with_capacity(rows.len());
    for (index, row) in rows.iter().enumerate() {
        if row["visible"] != true {
            items.push(denial(row));
            continue;
        }
        let value = literal(row, exact);
        let first = *anchors.entry(value.to_string()).or_insert(index);
        items.push(if first == index { value } else { json!(first) });
    }
    Value::Array(items)
}

fn get<'a>(replies: &Replies<'a>, key: &str) -> R<&'a Value> {
    replies.get(key).copied().ok_or("missing reply")
}

fn items(body: &Value, len: usize) -> R<&[Value]> {
    body["items"]
        .as_array()
        .filter(|v| v.len() == len)
        .map(Vec::as_slice)
        .ok_or("items")
}

fn single(
    replies: &Replies<'_>,
    row: &mut Value,
    pin: &str,
    ordered_read: &Value,
    ordered_claim: &Value,
) -> R<()> {
    let id = row["id"].as_str().ok_or("row id")?;
    let one = get(replies, &format!("read/{id}"))?;
    let view = get(replies, &format!("display/{id}"))?;
    let many = get(replies, &format!("reads/{id}"))?;
    let claims = get(replies, &format!("claims/{id}"))?;
    let batch = items(many, 1)?.first().ok_or("singleton")?;
    let claim = items(claims, 1)?.first().ok_or("singleton")?;
    if ordered_read != batch || ordered_claim != claim {
        return Err("batch order");
    }
    if many["revision"] != pin
        || claims["revision"] != pin
        || claim["claim"] != id
        || claim["phase"] != "paid"
        || claim["payer"] != row["payer"]
        || claim["by"] != "maker"
        || claim["text"] != *batch
    {
        return Err("singleton");
    }
    let (original, display) = if row["visible"] == true {
        if batch != &literal(row, true)
            || one != &json!({"value":batch})
            || view != &json!({"value":literal(row, false)})
        {
            return Err("literal");
        }
        (&one["value"], &view["value"])
    } else {
        let message = one["message"].as_str().ok_or("withheld")?;
        if batch != &denial(row)
            || one != view
            || one
                != &json!({
                    "refusal":"not_paid","bytes":row["size"],"sha256":row["sha"],"message":message
                })
        {
            return Err("withheld");
        }
        (one, view)
    };
    let source = json!([pin, id, row["at"]]);
    let identity = json!([row["size"], row["sha"]]);
    let routes = json!([
        ["read", super::width(one), ["original", original]],
        ["reads", super::width(many), ["original", batch]],
        ["claims", super::width(claims), ["original", claim["text"]]]
    ]);
    let fields = row.as_object_mut().ok_or("row")?;
    fields.insert("source".into(), source);
    fields.insert("identity".into(), identity);
    fields.insert("phase".into(), claim["phase"].clone());
    fields.insert("view".into(), json!(["display", display]));
    fields.insert("routes".into(), routes);
    Ok(())
}

pub(super) fn witness(
    version: &str,
    who: &str,
    pin: &str,
    rows: &[Value],
    requests: &[Value],
    answers: &[Value],
) -> R<Value> {
    let replies = results(version, requests, answers)?;
    let mut rows = rows.to_vec();
    for row in &mut rows {
        let visible = who == "maker" || row["payer"] == who;
        row.as_object_mut()
            .ok_or("row")?
            .insert("visible".into(), Value::Bool(visible));
    }
    for name in ["head", "reads", "claims", "same", "legacy"] {
        if get(&replies, name)?["revision"] != pin {
            return Err("head");
        }
    }
    if get(&replies, "same")?["items"] != indexed(&rows, true)
        || get(&replies, "legacy")?["items"] != indexed(&rows, false)
    {
        return Err("alias visibility");
    }
    let reads = items(get(&replies, "reads")?, rows.len())?;
    let claims = items(get(&replies, "claims")?, rows.len())?;
    for ((row, read), claim) in rows.iter_mut().zip(reads).zip(claims) {
        single(&replies, row, pin, read, claim)?;
    }
    let calls = requests
        .iter()
        .filter(|q| q["method"] == "tools/call")
        .count();
    Ok(json!({
        "key":format!("{version}/{who}"),"peer":[version,true],"pin":pin,"rows":rows,"calls":calls
    }))
}

#[cfg(test)]
mod integrity;
