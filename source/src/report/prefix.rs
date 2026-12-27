use super::{Graph, Result, Value, hash, json, require};

pub(super) const NAME: &str = "wtn-zyme#period_prefix";

pub(super) fn verify(g: &Graph, r: &Value) -> Result<()> {
    if !g.data.nodes.contains(NAME) {
        return require(r.get("prefix").is_none());
    }
    let spec: Value = serde_json::from_str(include_str!("../../../ci/prefix.json"))?;
    require(
        !r["period"].is_null()
            && r["prefix"] == spec
            && spec["proof"]["model"] == hash(include_bytes!("../../../proof/ledger/Prefix.smt2"))
            && spec["proof"]["safety"] == "unsat"
            && spec["matrix"]["source"] == r["peer"][2]
            && spec["matrix"]["op"] == 100
            && spec["matrix"]["dispatch"] == false
            && spec["matrix"]["retry"] == false,
    )
}

pub(crate) fn rows(g: &Graph) -> Vec<Value> {
    let Some(r) = &g.report else {
        return super::rows(g, false);
    };
    let p = &r["period"];
    if p.is_null() {
        return vec![json!(["unbound", "period"])];
    }
    let s = &p["score"];
    let mut out = vec![
        json!(["source", r["source"], r["artifacts"][1]]),
        json!([
            "peer",
            r["peer"],
            p["controls"][0][0],
            p["controls"][0][1],
            p["controls"][0][2],
            s["pairs"]
        ]),
        json!([
            "response_B",
            "wtn",
            "packed",
            "1000x",
            "wire_choice",
            "serial_choice"
        ]),
        json!([
            "response_B",
            s["bytes"][0],
            s["bytes"][1],
            s["wire_1000x"],
            s["wire_choice"],
            s["choice"]
        ]),
        json!([
            "serial",
            "98+99",
            r["paired"]["fields"],
            "stable",
            "no_loss",
            "gain",
            "1000x"
        ]),
    ];
    for i in 0..2 {
        let row = &s["rows"][i];
        for j in 0..2 {
            out.push(json!([
                row["op"],
                s["metrics"][j],
                row["before"][j],
                row["after"][j],
                row["stable"][j],
                row["no_loss"][j],
                row["gains"][j],
                row["met_1000x"][j]
            ]));
        }
    }
    out.push(json!([
        "proof",
        p["proof"]["lemmas"],
        p["proof"]["mutants"],
        p["matrix"]["rejected"],
        p["rejected"],
        p["proof"]["model"]
    ]));
    if !r["prefix"].is_null() {
        let m = &r["prefix"]["matrix"];
        out.push(json!([
            "prefix",
            "rows",
            "payload_B",
            "calls",
            "blocked",
            "max_reply_B",
            "rejected",
            "lemmas",
            "mutants"
        ]));
        out.push(json!([
            100,
            m["rows"],
            m["bytes"],
            m["calls"],
            m["blocked"],
            m["max_B"],
            m["rejected"],
            r["prefix"]["proof"]["lemmas"],
            r["prefix"]["proof"]["mutants"]
        ]));
    }
    out
}
