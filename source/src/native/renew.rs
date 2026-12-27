use super::{Result, Value, json, replies};

fn scope(cpu: &Value, b: &Value) -> Result<Value> {
    if b["repo"] != "kimjooyoon/wtn"
        || b["source"][1] != b["delivery"]["source"][0]
        || b["delivery"]["source"][1] != b["selected"]["source"][0]
    {
        return Err("supply".into());
    }
    let mut refs = b["source"].as_array().ok_or("source")?.clone();
    for sub in ["delivery", "selected"] {
        refs.extend_from_slice(
            b[sub]["source"]
                .as_array()
                .and_then(|s| s.get(1..))
                .ok_or("source")?,
        );
    }
    Ok(json!([
        cpu,
        [b["repo"], refs, b["lock"], b["selected"]["lock"]]
    ]))
}

fn call(run: &impl Fn(&[u8]) -> Result<Vec<u8>>, requests: &[Value]) -> Result<Vec<Value>> {
    let mut input = Vec::new();
    for frame in requests {
        if frame[0] != 55 || !(frame[1] == 4 || frame[1] == 5) {
            return Err("renew_op".into());
        }
        serde_json::to_writer(&mut input, frame)?;
        input.push(b'\n');
    }
    let rows = replies(&run(&input)?)?;
    if rows.len() != requests.len() {
        return Err("renew_response".into());
    }
    Ok(rows)
}

fn valid(r: &Value, op: u8) -> bool {
    let n = if op == 4 { 7 } else { 6 };
    r.as_array().is_some_and(|v| v.len() == n) && r[0] == 55 && r[1] == op && r[n - 1] == false
}

fn replay(scope: &Value, files: &Value, record: &Value, observed: &[Value]) -> bool {
    let p = &record["references"];
    let q = &p["lookup"][0];
    let a = &p["lookup"][1];
    let f = &p["actual"][0];
    let g = &p["actual"][1];
    let Some(recent) = p.get("recent") else {
        return false;
    };
    let Some(start) = f[3][0].as_u64() else {
        return false;
    };
    let renewed = if recent.is_null() {
        q[3].is_null() && observed.len() == 2
    } else {
        observed.len() == 3
            && valid(&observed[2], 5)
            && recent[0] == 55
            && recent[1] == 5
            && recent[2] == *scope
            && !recent[3].is_null()
            && observed[2][2] == *q
            && observed[2][3] == *a
            && observed[2][5] == false
    };
    let expected = json!([
        record["binary"][0],
        record["binary"][1],
        record["selected"]["binary"][0],
        record["selected"]["binary"][1]
    ]);
    p["v"] == 2
        && valid(a, 4)
        && valid(g, 4)
        && p["measurements_reused"] == 0
        && renewed
        && q[0] == 55
        && q[1] == 4
        && q[2] == *scope
        && f[0] == 55
        && f[1] == 4
        && f[2] == *scope
        && observed[0] == *a
        && observed[1] == *g
        && a[0] == 55
        && a[1] == 4
        && g[0] == 55
        && g[1] == 4
        && f[3][2] == expected
        && expected == *files
        && start > 0
        && f[3][1] == start
        && if a[3] == 0 {
            p["compiled"] == 0
                && g[3] == 0
                && q[3][2] == expected
                && q[3][1].as_u64().is_some_and(|n| n <= start)
        } else {
            p["compiled"] == 4
        }
}

fn probes(q: &Value) -> Vec<Value> {
    let mut queries = vec![q.clone(); 12];
    queries[1][3][1] = json!(5676);
    queries[2][3][1] = json!(5677);
    queries[3][4][0] = json!("stale");
    queries[4][4][4].as_array_mut().unwrap().reverse();
    queries[5][3][2].as_array_mut().unwrap().reverse();
    queries[6][4][3] = json!(5168);
    queries[7][4] = Value::Null;
    queries[8][4][2] = json!(176);
    queries[9][4][3] = json!(1951);
    queries[10][4][1] = json!(178);
    queries[11][2][0][2] = json!("unknown");
    queries
}

pub(super) fn check(run: impl Fn(&[u8]) -> Result<Vec<u8>>) -> Result<Value> {
    let table: Value = serde_json::from_slice(include_bytes!("../../../ci/references.json"))?;
    let binding: Value = serde_json::from_slice(include_bytes!("../../../ci/supply.json"))?;
    let row = &table[0];
    let scope = scope(&row[0], &binding)?;
    let files = &row[2];
    if scope[1] != row[1] || files.as_array().is_none_or(|v| v.len() != 4) {
        return Err("renew_source".into());
    }
    let missing = json!([55, 4, scope, null]);
    let after = json!([55, 4, scope, [5200, 5200, files]]);
    let initial = call(&run, &[missing.clone(), after.clone()])?;
    if !initial.iter().all(|r| valid(r, 4)) {
        return Err("renew_initial".into());
    }
    let q = json!([
        55,
        5,
        scope,
        [177, 5167, files],
        [initial[0][2], 177, 1952, 2077, files]
    ]);
    let variants = call(&run, &probes(&q))?;
    for (i, r) in variants.iter().enumerate() {
        if !valid(r, 5) || r[4] != (i < 2) || (r[3][3] == 0) != (i < 2) {
            return Err("renew_variants".into());
        }
    }
    let base = &variants[0];
    let good = json!({"binary":[files[0],files[1]],"selected":{"binary":[files[2],files[3]]},
      "references":{"v":2,"compiled":0,"lookup":[base[2],base[3]],"actual":[after,initial[1]],"recent":q,"measurements_reused":0}});
    let mut absent = good.clone();
    absent["references"]["recent"] = Value::Null;
    absent["references"]["compiled"] = json!(4);
    absent["references"]["lookup"] = json!([missing, initial[0]]);
    let mut rows = vec![good, absent];
    rows.extend(vec![rows[0].clone(); 7]);
    rows[2]["references"]
        .as_object_mut()
        .unwrap()
        .remove("recent");
    rows[3]["references"]["recent"][4][1] = json!(178);
    rows[4]["references"]["actual"][0][3][2][0] = json!("x");
    rows[5]["references"]["recent"][3][1] = json!(5677);
    let clock = rows[6]["references"]["lookup"][0][3][0]
        .as_u64()
        .ok_or("clock")?;
    rows[6]["references"]["lookup"][0][3][0] = json!(clock + 1);
    rows[7]["references"]["compiled"] = json!(4);
    rows[8]["references"]["measurements_reused"] = json!(1);
    let mut requests = Vec::new();
    let mut ranges = Vec::new();
    for row in &rows {
        let p = &row["references"];
        let start = requests.len();
        requests.extend([p["lookup"][0].clone(), p["actual"][0].clone()]);
        if !p["recent"].is_null() {
            requests.push(p["recent"].clone())
        }
        ranges.push(start..requests.len());
    }
    let got = call(&run, &requests)?;
    if initial[0][3] != 2 || initial[1][3] != 0 || got[2][4] != true {
        return Err("renew_reason".into());
    }
    for (i, range) in ranges.into_iter().enumerate() {
        if replay(&scope, files, &rows[i], &got[range]) != (i < 2) {
            return Err("renew_replay".into());
        }
    }
    Ok(
        json!({"v":1,"scope":"synthetic","ttl_s":3600,"accepted":2,"held":10,"rejected":rows.len()-2,"binaries":4,"measurements_reused":0,"dispatch":false}),
    )
}
