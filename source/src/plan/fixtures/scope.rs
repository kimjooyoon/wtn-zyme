use super::{Graph, Result, Value, catalog, json, original, reconnect, require};

const FILE: &str = "wtn-zyme/ci/fixtures.json";

fn bound(receipt: &Value, r: &Value) -> bool {
    let a = &receipt["artifact"];
    let attempt = &r["source"][2];
    if receipt["source"] != r["source"] || !attempt.is_u64() {
        return false;
    }
    if a == &r["artifacts"][0] {
        return true;
    }
    a[0] != r["artifacts"][0][0]
        && a[0] != r["artifacts"][1][0]
        && (a[2] == format!("z5-z1-{attempt}") || a[2] == format!("z5-l1-{attempt}"))
}

pub(crate) fn attach(g: &mut Graph, r: &Value) -> Result<()> {
    if !g.files.contains_key(FILE) {
        return require(
            r.get("fixtures").is_none() && r.get("reconnect").is_none(),
            "legacy",
            "unexpected",
        );
    }
    let f = &r["fixtures"];
    let expected: Value = serde_json::from_str(include_str!("../../../../ci/fixtures.json"))?;
    let c = catalog();
    require(
        f["suite"] == expected
            && expected["contract"] == c.anchor
            && f["overlap"]
                == json!({"parallel_readers":256,"before":256,"after_ack":256,
         "pinned":256,"racing":256,"torn_snapshot":0}),
        "suite",
        "unbound",
    )?;
    let receipt = &r["reconnect"];
    require(bound(receipt, r), "reconnect", "source")?;
    let recovery = reconnect::map(receipt)?;
    let deliveries = original::map(&r["execution"]["original"])?;
    require(
        g.repos.get("wtn").map(String::as_str) == deliveries["source"].as_str(),
        "wtn",
        "pin",
    )?;
    let node = |a: &Value| format!("run/{}/{}/{}", r["source"][1], r["source"][2], a[0]);
    let primary = node(&r["artifacts"][0]);
    let other = node(&receipt["artifact"]);
    g.data.nodes.extend([primary.clone(), other.clone()]);
    for row in expected["by_rank"].as_array().ok_or("counts")? {
        let index = row[0]
            .as_u64()
            .and_then(|n| n.checked_sub(1))
            .ok_or("rank")? as usize;
        let id = c.order.get(index).ok_or("rank")?;
        require(g.bound_task(id).is_some(), id, "task")?;
        g.data.link(id, "synthetic_cases", &primary);
    }
    for edge in deliveries["edges"].as_array().ok_or("original")? {
        let id = edge["id"].as_str().ok_or("target")?;
        require(
            g.bound_task(id).is_some_and(|v| v[2] == edge["op"]),
            id,
            "task",
        )?;
        g.data.link(id, "wtn_reply", &primary);
    }
    for (key, relation) in [("matched", "wtn_input"), ("missing", "indirect_only")] {
        for v in recovery[key].as_array().ok_or("connect")? {
            let id = v.as_str().ok_or("target")?;
            require(g.bound_task(id).is_some(), id, "task")?;
            g.data.link(id, relation, &other);
        }
    }
    Ok(())
}

pub(in crate::plan) fn facts(g: &Graph, id: &str) -> Vec<Value> {
    let start = (id.to_string(), String::new(), String::new());
    let mut out = Vec::new();
    for (_, kind, dest) in g.data.edges.range(start..).take_while(|(k, _, _)| k == id) {
        if matches!(
            kind.as_str(),
            "fixture" | "wtn_input" | "indirect_only" | "wtn_reply" | "verified_by"
        ) {
            out.push(json!([kind, dest]));
        }
    }
    if let Some(r) = &g.report
        && let Some(v) = g.bound_task(id)
    {
        let f = &r["fixtures"];
        if let Some(found) = f["suite"]["by_rank"]
            .as_array()
            .and_then(|rs| rs.iter().find(|row| row[0] == v[0]))
        {
            out.push(json!(["synthetic_cases", found[1], f["suite"]["digest"]]));
        }
        if id.starts_with("wtn-zyme#delivery_octets.")
            && let Ok(view) = original::map(&r["execution"]["original"])
            && let Some(edge) = view["edges"]
                .as_array()
                .and_then(|a| a.iter().find(|e| e["id"] == id))
        {
            out.push(json!(["scope", edge["jobs"], edge["limit"]]));
        }
    }
    if let Some(t) = g.trials.get(id) {
        out.push(json!([
            "trial",
            t["hold"],
            t["pairs"],
            t["error_bp"],
            ["worth", id]
        ]));
    } else if !g.inventory.verified.contains(id) {
        out.push(json!(["hold", "missing_accepted_pair", ["worth", id]]));
    }
    out
}

pub(crate) fn rows(g: &Graph) -> Vec<Value> {
    let Some(r) = &g.report else {
        return vec![json!(["unbound", "verified_report_required"])];
    };
    let s = &r["fixtures"]["suite"];
    if s.is_null() {
        return vec![json!(["unbound", "fixtures"])];
    }
    let mut out = vec![
        json!(["source", r["source"], r["artifacts"][0]]),
        json!(["synthetic", s["ids"], s["cases"], s["digest"]]),
        json!(["groups", s["groups"]]),
        json!(["overlap", r["fixtures"]["overlap"]]),
        json!([
            "strict_verified",
            g.inventory.verified.len(),
            "authority",
            []
        ]),
    ];
    for kind in ["wtn_reply", "wtn_input", "indirect_only"] {
        let ids: Vec<_> = g
            .data
            .edges
            .iter()
            .filter(|(_, rel, _)| rel == kind)
            .filter_map(|(id, _, _)| g.bound_task(id).map(|v| &v[2]))
            .collect();
        out.push(json!([kind, ids.len(), ids]));
    }
    out.push(json!([
        "reference",
        r["execution"]["original"]["source"],
        r["reconnect"]["reference"],
        r["reconnect"]["artifact"]
    ]));
    out
}
