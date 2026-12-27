use super::*;

pub(super) fn setup(rows: &[Value], pin: &str) -> Vec<Value> {
    if pin.is_empty() || !pin.is_ascii() {
        return Vec::new();
    }
    let mut ids = Vec::with_capacity(rows.len());
    let mut approved = Vec::with_capacity(rows.len());
    let mut keys = Vec::with_capacity(rows.len());
    for row in rows {
        let (Some(id), Some(at)) = (row["id"].as_str(), row["at"].as_u64()) else {
            return Vec::new();
        };
        ids.push(id);
        approved.push(json!([id, at]));
        keys.push(json!([pin, id, at]));
    }
    let Some(offset) = rows
        .first()
        .and_then(|row| row["at"].as_u64())
        .and_then(|at| at.checked_add(1))
    else {
        return Vec::new();
    };
    let mut jobs = Vec::with_capacity(8 * PROTOCOLS.len());
    for version in PROTOCOLS {
        let peer = json!([version, true]);
        jobs.push(job(
            &format!("{version}/read"),
            "mode",
            json!([peer, "read", "body"]),
            expected(version, "read", json!({})),
        ));
        jobs.push(job(
            &format!("{version}/hold"),
            "mode",
            json!([[version, false], "read", "body"]),
            json!({"hold":"original_required"}),
        ));
        for method in ["reads", "claims"] {
            let key = format!("{version}/{method}");
            let mut args = json!([peer, method, pin, approved, keys]);
            let want = expected(version, method, json!({"revision":pin,"ids":ids}));
            jobs.push(job(&key, "bind", args.clone(), want));
            let mut changed = args.clone();
            changed[4][0][0] = Value::String(stale(pin));
            jobs.push(job(&format!("{key}/stale"), "bind", changed, Value::Null));
            args[4][0][2] = json!(offset);
            jobs.push(job(&format!("{key}/offset"), "bind", args, Value::Null));
        }
    }
    jobs
}

fn plan<'a>(plans: &'a [Value], version: &str, method: &str) -> R<&'a Value> {
    let key = format!("{version}/{method}");
    let mut found = plans.iter().filter(|row| row["key"] == key);
    let value = found
        .next()
        .and_then(|row| row.get("value"))
        .ok_or("missing_plan")?;
    if found.next().is_some() || value["method"] != method || !value["arguments"].is_object() {
        return Err("invalid_plan");
    }
    Ok(value)
}

pub(super) fn call(id: &str, plan: &Value, args: Value) -> Value {
    let mut params = json!({"name":plan["method"],"arguments":args});
    if let Some(meta) = plan.get("_meta") {
        params["_meta"] = meta.clone();
    }
    json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":params})
}

pub(super) fn rpc(version: &str, plans: &[Value]) -> R<Vec<Value>> {
    if !PROTOCOLS.contains(&version) {
        return Err("protocol");
    }
    let read = plan(plans, version, "read")?;
    let reads = plan(plans, version, "reads")?;
    let claims = plan(plans, version, "claims")?;
    let args = &reads["arguments"];
    let pin = args["revision"]
        .as_str()
        .filter(|s| !s.is_empty() && s.is_ascii())
        .ok_or("revision")?;
    let ids = args["ids"]
        .as_array()
        .filter(|v| !v.is_empty())
        .ok_or("ids")?;
    if *read != expected(version, "read", json!({})) {
        return Err("read_plan");
    }
    for (method, batch) in [("reads", reads), ("claims", claims)] {
        if *batch != expected(version, method, json!({"revision":pin,"ids":ids})) {
            return Err("batch_plan");
        }
    }
    let mut requests = Vec::with_capacity(8 + 4 * ids.len());
    if let Some(init) = read.get("initialize") {
        let mut params = init.clone();
        params["capabilities"] = json!({});
        params["clientInfo"] = json!({"name":"zyme","version":"1"});
        requests.push(json!({"jsonrpc":"2.0","id":"init","method":"initialize","params":params}));
        requests.push(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    }
    let mut head = read.clone();
    head["method"] = json!("ledger_head");
    requests.push(call("head", &head, json!({})));
    requests.push(call("reads", reads, args.clone()));
    requests.push(call("claims", claims, claims["arguments"].clone()));
    let mut changed = args.clone();
    changed["revision"] = Value::String(stale(pin));
    requests.push(call("stale", reads, changed));
    let mut same = args.clone();
    same["same_text"] = json!(true);
    requests.push(call("same", reads, same.clone()));
    same.as_object_mut().ok_or("arguments")?.remove("original");
    requests.push(call("legacy", reads, same));
    for id in ids {
        let id = id.as_str().ok_or("id")?;
        let mut single = read["arguments"].clone();
        single["id"] = json!(id);
        requests.push(call(&format!("read/{id}"), read, single));
        requests.push(call(&format!("display/{id}"), read, json!({"id":id})));
        for (method, batch) in [("reads", reads), ("claims", claims)] {
            let mut one = batch["arguments"].clone();
            one["ids"] = json!([id]);
            requests.push(call(&format!("{method}/{id}"), batch, one));
        }
    }
    Ok(requests)
}

#[cfg(test)]
mod arguments;
