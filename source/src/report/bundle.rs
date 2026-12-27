use super::{Graph, Result, Value, hash, json, metric, require};
use wtn_zyme::checks::bundle;

pub(super) const KEY: &str = "wtn-zyme#task_bundle";
pub(super) const MEASURE: &str = "wtn-zyme#bundle_costs";

pub(super) fn verify(b: &Value, vectors: &Value) -> Result<()> {
    let gate = &b["gate"];
    let samples = &b["samples"];
    let score = &b["score"];
    let checked = bundle::score(samples).map_err(|_| "samples")?;
    require(
        b.as_object().is_some_and(|v| v.len() == 4)
            && b["rejected"] == 10
            && gate == &bundle::contract()["gate"]
            && gate["matrix"]["tasks"] == vectors["accepted"]
            && gate["matrix"]["vectors"] == vectors["hashes"]["vectors"]
            && gate["proof"]["model"] == hash(include_bytes!("../../../proof/ledger/bundle.smt2"))
            && gate["proof"]["safety"] == "unsat"
            && gate["proof"]["counterexamples"] == "sat"
            && score == &checked,
    )?;
    for (i, v) in samples.as_array().ok_or("samples")?.iter().enumerate() {
        let row = &score["rows"][i];
        for m in [0, 1] {
            metric(row, m)?;
            for (s, k) in ["before", "after"].iter().enumerate() {
                let mut observed: Vec<_> = v[1]
                    .as_array()
                    .ok_or("raw")?
                    .iter()
                    .map(|sample| sample[2][s][m].as_u64().ok_or("sample"))
                    .collect::<std::result::Result<_, _>>()?;
                observed.sort_unstable();
                require(
                    observed.len() == 31
                        && row[k][m][0] == observed[0]
                        && row[k][m][1] == observed[15]
                        && row[k][m][2] == observed[30],
                )?;
            }
        }
    }
    Ok(())
}

pub(crate) fn rows(g: &Graph) -> Vec<Value> {
    let Some(r) = &g.report else {
        return super::rows(g, false);
    };
    let b = &r["bundle"];
    if b.is_null() {
        return vec![json!(["unbound", "bundle"])];
    }
    let gate = &b["gate"];
    let m = &gate["matrix"];
    let p = &gate["proof"];
    let score = &b["score"];
    let mut rows = vec![
        json!(["source", r["source"], r["artifacts"]]),
        json!([
            "ordered_preview_data",
            score["arms"],
            score["choice"],
            score["pairs"],
            "no_dispatch",
            "aggregate_only"
        ]),
        json!([
            "vectors",
            m["tasks"],
            m["comparisons"],
            m["duplicates"],
            m["rejected"],
            m["vectors"]
        ]),
        json!(["proof", p["lemmas"], p["mutants"], p["model"]]),
        json!([
            "profile",
            "rows",
            "unique",
            "input52_B",
            "input71_B",
            "data_B",
            "elapsed_ns",
            "peak_rss_B"
        ]),
        json!([
            score["fields"],
            "before",
            "after",
            "stable",
            "no_loss",
            "met_1000x"
        ]),
    ];
    for (i, raw) in b["samples"].as_array().unwrap().iter().enumerate() {
        let s = &raw[0];
        let w = &score["rows"][i];
        let pair = |j: usize| {
            json!([
                w["before"][j],
                w["after"][j],
                w["stable"][j],
                w["no_loss"][j],
                w["met_1000x"][j]
            ])
        };
        rows.push(json!([
            s[0],
            s[1],
            s[2],
            s[3][0][0],
            s[3][1][0],
            s[3][2][0],
            pair(0),
            pair(1)
        ]));
    }
    rows
}
