use super::*;

fn cases(w: &Value, rows: &[Value], r: &Value, out: &mut Vec<Value>) -> R<()> {
    let session = w["key"].as_str().ok_or("session")?;
    let id = r["id"].as_str().ok_or("id")?;
    let key = &r["source"];
    let visible = r["visible"].as_bool().ok_or("visible")?;
    let routes = r["routes"].as_array().ok_or("routes")?;
    if routes.len() != 3 {
        return Err("routes");
    }
    let mut emit = |suffix: &str, op: &str, args: Value, want: Value| {
        out.push(job(&format!("{session}/{id}/{suffix}"), op, args, want));
    };
    for route in routes {
        let method = route[0].as_str().ok_or("method")?;
        let want = if visible {
            json!([key, "equal", r["identity"]])
        } else {
            json!([key, "withheld"])
        };
        emit(method, "compare", json!([key, r["hex"], route[2]]), want);
    }
    let status = if visible {
        "original_read_needed"
    } else {
        "withheld"
    };
    emit(
        "display",
        "compare",
        json!([key, r["hex"], r["view"]]),
        json!([key, status]),
    );

    let reversed = routes.iter().rev().collect::<Vec<_>>();
    let version = w["peer"][0].as_str().ok_or("version")?;
    for (i, route) in routes.iter().enumerate() {
        let method = route[0].as_str().ok_or("method")?;
        let pin = if i == 0 { None } else { Some(&w["pin"]) };
        let need = if i == 2 { "claim_body" } else { "body" };
        let args = json!([w["peer"], need, visible, r["identity"], pin, reversed]);
        let want = if visible {
            let extra = match pin {
                Some(revision) => json!({"revision":revision}),
                None => json!({}),
            };
            let mut plan = expected(version, method, extra);
            plan["bytes"] = route[1].clone();
            plan
        } else {
            json!({"hold":"missing_scope"})
        };
        emit(&format!("route/{method}"), "route", args, want);
    }
    if visible && matches!(id, "bin" | "text") {
        let other_id = if id == "bin" { "text" } else { "bin" };
        let other = rows
            .iter()
            .find(|row| row["id"] == other_id)
            .ok_or("collision")?;
        emit(
            "collision",
            "compare",
            json!([key, r["hex"], other["routes"][0][2]]),
            json!([key, "different", other["identity"]]),
        );
        let options = json!([["read", routes[0][1], r["view"]], other["routes"][1]]);
        emit(
            "collision-route",
            "route",
            json!([w["peer"], "body", true, r["identity"], null, options]),
            json!({"hold":"no_exact_route"}),
        );
    }
    if visible && id == "invalid" {
        let hex = routes[0][2][1]["hex"].as_str().ok_or("hex")?;
        if hex.len() < 4 || !hex.is_ascii() {
            return Err("hex");
        }
        let end = r["at"]
            .as_u64()
            .and_then(|at| at.checked_add(3))
            .ok_or("end")?;
        let want = json!([key, end, [[192, 128, 0], 3, false], r["sha"]]);
        let parts = json!([[8, 0, &hex[..1]], [8, 1, &hex[1..4]], [8, 4, &hex[4..]]]);
        emit("decode", "decode", json!([key, 8, 3, parts]), want.clone());
        emit(
            "assemble",
            "assemble",
            json!([key, 3, [[0, &hex[..4]], [2, &hex[4..]]]]),
            want,
        );
    }
    Ok(())
}

pub(super) fn compare(w: &Value) -> R<Vec<Value>> {
    let session = w["key"].as_str().ok_or("session")?;
    let rows = w["rows"].as_array().ok_or("rows")?;
    let mut out = Vec::new();
    let mut hidden = Vec::new();
    let mut checks = Vec::new();
    let mut mismatches = Vec::new();
    for r in rows {
        cases(w, rows, r, &mut out)?;
        let visible = r["visible"].as_bool().ok_or("visible")?;
        if !visible {
            hidden.push(r);
        }
        let mut sha = r["sha"].clone();
        if r["id"] == "bin" {
            sha = Value::String(stale(sha.as_str().ok_or("sha")?));
            if visible {
                let at = r["at"].as_u64().ok_or("at")?;
                let end = at
                    .checked_add(r["size"].as_u64().ok_or("size")?)
                    .ok_or("end")?;
                mismatches.push(json!([r["id"], at, end]));
            }
        }
        checks.push(json!([r["source"], [[r["size"], sha]]]));
    }
    if !hidden.is_empty() {
        let identities = hidden
            .iter()
            .map(|r| json!([r["id"], r["identity"]]))
            .collect::<Vec<_>>();
        let reasons = vec!["missing_scope"; hidden.len()];
        for i in 0..2 {
            let denied = hidden
                .iter()
                .rev()
                .map(|r| json!([r["id"], r["routes"][i][2][1]]))
                .collect::<Vec<_>>();
            out.push(job(
                &format!("{session}/denials/{i}"),
                "denials",
                json!([identities, denied]),
                json!({"reasons":reasons,"requests":[]}),
            ));
        }
    }
    let replies = rows
        .iter()
        .rev()
        .map(|r| json!([r["source"], r["routes"][1][2]]))
        .collect::<Vec<_>>();
    let unresolved = hidden.iter().map(|r| &r["id"]).collect::<Vec<_>>();
    out.push(job(
        &format!("{session}/changes"),
        "changes",
        json!([checks, replies]),
        json!({"mismatches":mismatches,"unresolved":unresolved}),
    ));
    Ok(out)
}

#[cfg(test)]
mod cuts;
