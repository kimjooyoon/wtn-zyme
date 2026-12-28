use super::{Graph, Result, Value, json, require};
use crate::native::claim_build;
const KEY: &str = "wtn-zyme#claim_build";
const SNAP: &str = "wtn-zyme#verified_snapshot";

fn cache(p: &Value, host: &Value, files: &Value) -> Result<()> {
    let spec: Value = serde_json::from_slice(include_bytes!("../../../ci/supply.json"))?;
    let scope = json!([
        host,
        [
            spec["repo"],
            [
                spec["source"][0],
                spec["source"][1],
                spec["delivery"]["source"][1],
                spec["selected"]["source"][1]
            ],
            spec["lock"],
            spec["selected"]["lock"]
        ]
    ]);
    let mut agent = wtn_zyme::Agent::open(None).map_err(|_| "cache_agent")?;
    let mut replay = |op: u8, row: &Value| -> Result<Value> {
        require(row[0] == 55 && row[1] == op && row[2] == scope)?;
        agent.request(row).map_err(|_| "cache_replay".into())
    };
    let [lookup, verdict] = p["lookup"].as_array().ok_or("lookup")?.as_slice() else {
        return Err("lookup_shape".into());
    };
    let [actual, closed] = p["actual"].as_array().ok_or("actual")?.as_slice() else {
        return Err("actual_shape".into());
    };
    require(
        p["v"] == 2
            && p["measurements_reused"] == 0
            && p.get("recent").is_some()
            && replay(4, lookup)? == *verdict
            && replay(4, actual)? == *closed
            && actual[3][2] == *files
            && actual[3][0] == actual[3][1]
            && actual[3][0].as_u64().is_some_and(|n| n > 0),
    )?;
    let recent = &p["recent"];
    if recent.is_null() {
        require(lookup[3].is_null())?;
    } else {
        let answer = replay(5, recent)?;
        require(
            !recent[3].is_null()
                && answer[2] == *lookup
                && answer[3] == *verdict
                && answer[5] == false,
        )?;
    }
    if verdict[3] == 0 {
        require(
            p["compiled"] == 0
                && closed[3] == 0
                && lookup[3][2] == *files
                && lookup[3][1].as_u64() <= actual[3][1].as_u64(),
        )
    } else {
        require(p["compiled"] == 4)
    }
}

pub(super) fn attach(g: &mut Graph, r: &Value, gate: &Value) -> Result<()> {
    if r.get("claim_build").is_none() {
        return Ok(());
    }
    require(g.data.nodes.contains(KEY))?;
    let [data, refs, cost, files] = r["claim_build"]
        .as_array()
        .ok_or("missing_claim_build")?
        .as_slice()
    else {
        return Err("claim_build_shape".into());
    };
    claim_build::verify(data)?;
    let src = &r["source"];
    let rc = &r["reconnect"];
    let artifact = &r["artifacts"][0];
    let host = &rc["host"];
    let platform = match host[1].as_str() {
        Some("aarch64-apple-darwin") => "arm64_apple",
        Some("aarch64-unknown-linux-gnu") => "arm64_linux",
        _ => return Err("claim_cpu".into()),
    };
    let scope = &data[0][0];
    require(
        g.data.nodes.contains(SNAP)
            && rc["artifact"] == *artifact
            && rc["source"] == *src
            && rc["wtn"] == files[3]
            && scope[0] == src[0]
            && scope[1] == src[1]
            && scope[2] == src[2]
            && scope[3] == platform
            && data[3][0] == *scope
            && gate["ledger"][0][2] == platform
            && data[3][7] != data[0][7]
            && cost.as_array().is_some_and(|a| a.len() == 5)
            && cost[0] == 1095
            && cost[1] == "recovery.pair"
            && cost[2] == 0
            && cost[3].is_u64()
            && cost[3].as_u64() >= data[5][3].as_u64()
            && cost[4].as_u64().is_some_and(|n| n > 0),
    )?;
    cache(refs, host, files)?;
    let key = format!("run/{}/{}/{}", src[1], src[2], artifact[0]);
    require(g.data.nodes.contains(&key))?;
    for name in [KEY, "wtn-zyme#ci_reference"] {
        g.data.link(name, "measured_by", &key);
    }
    for name in [KEY, SNAP] {
        g.data.link(name, "checked_by", &key);
    }
    for k in [0, 3] {
        let binary = data[k][7].as_str().ok_or("build_digest")?;
        g.data.nodes.insert(binary.to_owned());
        g.data
            .link(KEY, if k == 0 { "producer" } else { "consumer" }, binary);
        g.data.link(binary, "observed_on", &key);
    }
    Ok(())
}

fn state(refs: &Value) -> Value {
    let lookup = &refs["lookup"][1];
    let actual = &refs["actual"][1];
    json!(["references",{
        "compiled":refs["compiled"],"key":lookup[2],
        "reason":lookup[3],"mismatch":lookup[4],
        "actual_reason":actual[3],"actual_mismatch":actual[4],
        "outputs_verified":actual[3]==0,"bits":["source_0","source_1","delivery","selected"]
    }])
}

pub(crate) fn rows(g: &Graph, selector: Option<&Value>) -> Option<Vec<Value>> {
    let Some(report) = g.report.as_ref().filter(|r| r.get("claim_build").is_some()) else {
        return Some(vec![json!(["hold", "unmeasured", "claim_build"])]);
    };
    let r = &report["claim_build"];
    let row = &r[0];
    let refs = &r[1];
    let name = &row[4][2];
    let source = json!([
        "source",
        report["source"],
        report["artifacts"][0],
        report["reconnect"]["host"]
    ]);
    if let Some(k) = selector {
        if k == name {
            return Some(vec![
                source,
                json!(["request", 55, 9, row[0], row[3]]),
                json!(["reply", row[4]]),
                json!(["proof", row[6]]),
                json!(["outputs", refs["actual"]]),
            ]);
        }
        return Some(vec![json!(["hold", "unmeasured", "claim_build"])]);
    }
    Some(vec![
        source,
        json!(["claim_build",name,{"compiler_reused":row[4][5],"reason":row[4][3],"target_shared":row[2][3]==0,"measurements_reused":false,"dispatch":false,"authority":[]}]),
        json!(["cargo", "total", "fresh", "fresh_mask", "binary_sha256"]),
        json!(["bridge", row[0][5], row[0][6], row[0][4], row[0][7]]),
        json!(["claim", row[3][5], row[3][6], row[3][4], row[3][7]]),
        state(refs),
        json!(["phase", "ms", "peak_B"]),
        json!([row[5][1], row[5][3], row[5][4]]),
        json!([r[2][1], r[2][3], r[2][4]]),
        json!(["work", ["claim_build", name]]),
        json!(["links", KEY]),
    ])
}

#[test]
fn replay_the_reference_scope_before_reporting_work() {
    let table: Value =
        serde_json::from_slice(include_bytes!("../../../ci/references.json")).unwrap();
    let row = &table[0];
    let (host, files) = (&row[0], &row[2]);
    let scope = json!([host, row[1]]);
    let mut a = wtn_zyme::Agent::open(None).unwrap();
    let mut reply = |q: &Value| a.request(q).unwrap();
    let actual = json!([55, 4, scope, [10, 10, files]]);
    let closed = reply(&actual);
    let lookup = json!([55, 4, scope, null]);
    let verdict = reply(&lookup);
    assert_eq!(closed[3], 0);
    let mut p = json!({"v":2,"measurements_reused":0,"recent":null,"compiled":4,
        "lookup":[lookup,verdict],"actual":[actual,closed]});
    cache(&p, host, files).unwrap();
    p["compiled"] = json!(0);
    assert!(cache(&p, host, files).is_err());
    let recent = json!([55, 5, scope, [1, 9, files], null]);
    let answer = reply(&recent);
    p["lookup"] = json!([answer[2], answer[3]]);
    assert!(cache(&p, host, files).is_err());
    p["recent"] = recent;
    cache(&p, host, files).unwrap();
    for (ptr, v) in [
        ("/lookup/1/6", json!(true)),
        ("/recent/3/0", json!(0)),
        ("/compiled", json!(4)),
        ("/actual/0/3/1", json!(11)),
        ("/measurements_reused", json!(1)),
    ] {
        let mut bad = p.clone();
        *bad.pointer_mut(ptr).unwrap() = v;
        assert!(cache(&bad, host, files).is_err(), "{ptr}");
    }
    let mut altered = files.clone();
    altered[0] = json!("e".repeat(64));
    altered[3] = json!("d".repeat(64));
    let observed = json!([55, 4, scope, [4000, 4000, altered]]);
    let stale = json!([55, 5, scope, [10, 4000, files], null]);
    let answer = reply(&stale);
    let q = json!({"v":2,"measurements_reused":0,"recent":stale,"compiled":4,
        "lookup":[answer[2],answer[3]],"actual":[observed,reply(&observed)]});
    cache(&q, host, &altered).unwrap();
    let s = state(&q);
    assert_eq!(s[1]["reason"], 4);
    assert_eq!(s[1]["mismatch"], 0);
    assert_eq!(s[1]["actual_reason"], 5);
    assert_eq!(s[1]["actual_mismatch"], 9);
    assert_eq!(s[1]["outputs_verified"], false);
    let g = Graph::default();
    assert_eq!(rows(&g, None).unwrap()[0][0], "hold");
}
