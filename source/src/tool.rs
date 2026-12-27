use crate::{Graph, Result, Value, json, rpc};

const OPS: &[&str] = &[
    "api",
    "next",
    "terms",
    "find",
    "outcome",
    "outcomes",
    "checkpoint",
    "batch",
    "goals",
    "choose",
    "counts",
    "plan",
    "stage",
    "roadmap",
    "feature",
    "why",
    "worth",
    "lookup",
    "preview",
    "work",
    "forecast",
    "spec",
    "example",
    "probe",
    "criteria",
    "samples",
    "milestones",
    "metric",
    "features",
    "file",
    "links",
    "route",
    "where",
    "impact",
    "repos",
    "copies",
    "cases",
    "hold",
    "open",
    "changed",
    "large",
];

fn definition() -> Value {
    json!({"name":"zyme_graph","description":"Read-only. work(n) -> [lane,count,families,query], work(id) dependencies, work(checks|pins|versions). batch -> batch(groups|missing|checks|schedule|evidence|costs|fold|cycle|period|retained|coverage|bundle|stream). lookup(id|task_name) -> preview(id) synthetic, preview([id,args]) pure, preview([id,null,seal]) compact. next -> feature|why|worth by id. [inspect,zyme,args] -> zyme(args) for schema. terms(prefix) -> find(word or fields) -> feature. outcomes -> outcome by key. Synthetic probe. Page [stamp,n,next,rows]. Bytes include LF.",
        "annotations":{"readOnlyHint":true,"destructiveHint":false,"openWorldHint":false,"idempotentHint":true},
        "inputSchema":{"type":"object","additionalProperties":false,"required":["op"],
        "default":{"op":"next"},"properties":{
            "op":{"type":"string","enum":OPS},"key":{"type":["string","integer","array","object","null"]},
            "bytes":{"type":"integer","minimum":128,"maximum":4096,"default":768},
            "remaining":{"type":"integer","minimum":0},"reserve":{"type":"integer","minimum":0},
            "next":{"type":"array","minItems":2,"maxItems":2}}}})
}

fn answer(g: &Graph, args: &Value) -> Option<Value> {
    let fields = args.as_object()?;
    if fields.keys().any(|k| {
        !matches!(
            k.as_str(),
            "op" | "key" | "bytes" | "remaining" | "reserve" | "next"
        )
    }) || (fields.contains_key("reserve") && !fields.contains_key("remaining"))
    {
        return None;
    }
    let op = fields.get("op")?.as_str()?;
    if !OPS.contains(&op) {
        return None;
    }
    let key = fields
        .get("key")
        .filter(|v| !v.is_null())
        .cloned()
        .unwrap_or_else(|| json!(""));
    if !(key.is_string() || key.is_u64() || key.is_array() || key.is_object()) {
        return None;
    }
    let num = |k: &str, n: u64| fields.get(k).map_or(Some(n), Value::as_u64);
    let max = num("bytes", 768)?;
    if !(128..=4096).contains(&max) {
        return None;
    }
    let cap = max.min(num("remaining", u64::MAX)?.saturating_sub(num("reserve", 0)?));
    if cap < 128 {
        return Some(json!({"need":128}));
    }
    let mut request = json!([op, key, cap]);
    if let Some(cursor) = fields.get("next") {
        request.as_array_mut()?.push(cursor.clone());
    }
    if serde_json::to_vec(&request).ok()?.len() >= 4096 {
        return None;
    }
    let page = g.ask(&request)?;
    Some(if page[0] == -1 {
        json!({"need":page[2]})
    } else {
        page
    })
}

pub fn serve(g: Graph) -> Result<bool> {
    rpc::serve(
        std::io::stdin().lock(),
        std::io::stdout().lock(),
        definition(),
        |args| answer(&g, args).unwrap_or_else(|| json!({"fault":"invalid"})),
    )
    .map_err(|_| "transport")?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn context_is_bounded_and_scope_is_fixed() {
        let g = Graph::default();
        assert!(definition()["annotations"]["readOnlyHint"] == true);
        let page = answer(&g, &json!({"op":"roadmap","remaining":512,"reserve":256})).unwrap();
        assert!(serde_json::to_vec(&page).unwrap().len() < 256);
        assert!(!page[2].is_null());
        assert!(answer(&g, &json!({"op":"roadmap","next":page[2],"key":"done"})).is_none());
        assert_eq!(
            answer(&g, &json!({"op":"goals","remaining":4,"reserve":5})).unwrap()["need"],
            128
        );
        for bad in [
            json!({}),
            json!({"op":"slice"}),
            json!({"op":"goals","pin":1}),
            json!({"op":"counts","bytes":4097}),
            json!({"op":"goals","reserve":1}),
        ] {
            assert!(answer(&g, &bad).is_none());
        }
    }
}
