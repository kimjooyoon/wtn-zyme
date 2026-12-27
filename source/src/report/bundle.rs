use super::{Graph, Result, Value, hash, json, metric, require};
use wtn_zyme::checks::{bundle, stream};

pub(super) const KEY: &str = "wtn-zyme#task_bundle";
pub(super) const MEASURE: &str = "wtn-zyme#bundle_costs";
pub(super) const STREAM: &str = "wtn-zyme#stream_bundle";
pub(super) const COST: &str = "wtn-zyme#stream_costs";
pub(super) const REUSE: &str = "wtn-zyme#ci_recent";

pub(super) fn verify_stream(b: &Value, prior: &Value) -> Result<()> {
    let gate = &b["gate"];
    require(
        b.as_object().is_some_and(|v| v.len() == 4)
            && b["rejected"] == 10
            && gate == &stream::contract()["gate"]
            && gate["matrix"]["tasks"] == prior["gate"]["matrix"]["tasks"]
            && gate["proof"]["eager"] == prior["gate"]["proof"]["model"]
            && gate["proof"]["model"] == hash(include_bytes!("../../../proof/ledger/stream.smt2"))
            && gate["proof"]["safety"] == "unsat"
            && gate["renew"]["measurements_reused"] == 0
            && b["score"] == stream::score(&b["samples"]).map_err(|_| "samples")?,
    )?;
    for (i, profile) in b["samples"].as_array().ok_or("samples")?.iter().enumerate() {
        let base = &prior["samples"][i][0];
        for k in 0..3 {
            require(profile[0][k] == base[k])?;
        }
        require(profile[0][3][0] == base[3][1])?;
        let row = &b["score"]["rows"][i];
        let (a, g) = metric(row, 0)?;
        let (c, h) = metric(row, 1)?;
        require(b["score"]["choice"][i] == u64::from(a && c && (g || h)))?;
    }
    check_samples(&b["samples"], &b["score"])
}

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
    check_samples(samples, score)
}

fn check_samples(samples: &Value, score: &Value) -> Result<()> {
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

pub(crate) fn rows(g: &Graph, key: &str) -> Vec<Value> {
    let Some(r) = &g.report else {
        return super::rows(g, false);
    };
    let b = &r[key];
    if b.is_null() {
        return vec![json!(["unbound", key])];
    }
    let gate = &b["gate"];
    let m = &gate["matrix"];
    let p = &gate["proof"];
    let score = &b["score"];
    if key == "stream" {
        let mut rows = vec![
            json!(["source", r["source"], r["artifacts"]]),
            json!([
                score["scope"],
                score["argv"],
                score["choice"],
                score["pairs"],
                "no_dispatch"
            ]),
            json!([
                "frames",
                m["frames"],
                m["accepted"],
                m["rejected"],
                m["interleaved"],
                m["sha256"]
            ]),
            json!(["proof", p["lemmas"], p["mutants"], p["model"], p["eager"]]),
            json!(["ci_recent", gate["renew"]]),
            json!([
                "profile",
                "rows",
                "unique",
                "input",
                "output",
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
                s[3][0],
                s[3][1],
                pair(0),
                pair(1)
            ]));
        }
        return rows;
    }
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
