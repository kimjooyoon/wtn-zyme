use super::*;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn join(w: &Value, decisions: &[Value]) -> R<Vec<Value>> {
    let prefix = w["key"].as_str().ok_or("session key")?;
    let rows = w["rows"].as_array().ok_or("session rows")?;
    let mut index = BTreeMap::new();
    for decision in decisions {
        let key = decision["key"].as_str().ok_or("decision key")?;
        let value = decision.get("value").ok_or("decision value")?;
        if index.insert(key, value).is_some() {
            return Err("duplicate decision");
        }
    }
    let key = |suffix: &str| format!("{prefix}/{suffix}");
    let value = |suffix: &str| {
        index
            .get(key(suffix).as_str())
            .copied()
            .ok_or("missing decision")
    };
    let mut reads = Vec::with_capacity(rows.len());
    let mut claims = Vec::with_capacity(rows.len());
    let mut reusable = Vec::new();
    let mut unresolved = Vec::new();
    for row in rows {
        let id = row["id"].as_str().ok_or("row id")?;
        let visible = row["visible"].as_bool().ok_or("row visibility")?;
        let source = row.get("source").ok_or("row source")?;
        let phase = row.get("phase").ok_or("row phase")?;
        let identity = row.get("identity").ok_or("row identity")?;
        let reply = row["routes"][2].get(2).ok_or("claim route")?;
        reads.push(value(&format!("{id}/read"))?);
        claims.push(json!([source, phase, identity, visible, reply]));
        if visible {
            reusable.push(json!([id, phase, identity]));
        } else {
            unresolved.push(id);
        }
    }
    reads.reverse();
    let mut jobs = vec![job(
        &key("join"),
        "claims",
        json!([reads, true, claims]),
        json!({"reusable":reusable,"unresolved":unresolved}),
    )];
    for row in rows
        .iter()
        .filter(|r| r["id"] == "invalid" && r["visible"] == true)
    {
        let decoded = value("invalid/decode")?.get(2).ok_or("decode result")?;
        let assembled = value("invalid/assemble")?.get(2).ok_or("assemble result")?;
        let sha = row["sha"].as_str().ok_or("invalid digest")?;
        jobs.push(job(
            &key("review"),
            "review",
            json!([decoded, "auto"]),
            json!(["digest", sha]),
        ));
        jobs.push(job(
            &key("hold-text"),
            "review",
            json!([assembled, "text"]),
            json!({"hold":"invalid_utf8"}),
        ));
    }
    for row in rows
        .iter()
        .filter(|r| r["id"] == "text" && r["visible"] == true)
    {
        let text = row["routes"][0][2][1].as_str().ok_or("text route")?;
        let points: Vec<_> = text.chars().map(u32::from).collect();
        let size = row["size"].as_u64().ok_or("text size")?;
        jobs.push(job(
            &key("review-text"),
            "review",
            json!([[points, size, true], "auto"]),
            json!(["text", text]),
        ));
    }
    Ok(jobs)
}

pub(super) fn report(seen: &[Value], proof: &[Value]) -> R<Value> {
    let roles = ["p", "maker", "anonymous"];
    let ids = ["private", "bin", "text", "escaped", "invalid", "limit"];
    if seen.len() != PROTOCOLS.len() * roles.len() {
        return Err("sessions");
    }
    for (i, session) in seen.iter().enumerate() {
        let key = format!("{}/{}", PROTOCOLS[i / roles.len()], roles[i % roles.len()]);
        if session["key"] != key {
            return Err("sessions");
        }
    }
    let mut cases = 0usize;
    let mut visible = 0usize;
    let mut limit = 0usize;
    let mut calls = 0u64;
    for session in seen {
        let rows = session["rows"].as_array().ok_or("coverage")?;
        if rows.len() != ids.len()
            || rows.iter().zip(ids).any(|(row, id)| row["id"] != id)
            || rows[ids.len() - 1]["size"] != 4096
            || rows[1]["hex"] != "ff"
            || rows[2]["hex"] != "6666"
        {
            return Err("coverage");
        }
        calls = calls
            .checked_add(session["calls"].as_u64().ok_or("calls")?)
            .ok_or("calls")?;
        cases += rows.len();
        for row in rows {
            visible += usize::from(row["visible"].as_bool().ok_or("coverage")?);
            limit += usize::from(row["size"] == 4096);
        }
    }
    let mut ops = BTreeMap::<&str, usize>::new();
    let mut keys = BTreeSet::new();
    let shape = json!({"rejected":"shape"});
    let mut rejected = 0usize;
    for item in proof {
        if !keys.insert(item["key"].as_str().ok_or("coverage")?) {
            return Err("coverage");
        }
        *ops.entry(item["op"].as_str().ok_or("coverage")?)
            .or_default() += 1;
        rejected += usize::from(item["value"] == shape);
    }
    if cases != 36 || ops.len() != 10 {
        return Err("coverage");
    }
    Ok(json!({
        "v":1,"protocols":PROTOCOLS,"sessions":seen.len(),"cases":cases,
        "visible":visible,"withheld":cases-visible,"limit4096":limit,
        "wtn_calls":calls,"stale_rejected":seen.len(),"zyme_calls":proof.len(),
        "shape_rejected":rejected,"ops":ops,"authority":"none","dispatch":false
    }))
}

#[cfg(test)]
mod bindings;
