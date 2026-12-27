use super::{Graph, Result, Value, hash, json, metric, require};

pub(super) const NAME: &str = "wtn-zyme#wtn_snapshot_fold";
pub(super) const CYCLE: &str = "wtn-zyme#wtn_snapshot_cycle";

pub(super) fn verify(key: &str, f: &Value) -> Result<()> {
    let spec: Value = serde_json::from_str(include_str!("../../../src/checks/graph.json"))?;
    let fixed = &spec[key];
    let (mode, prior, model): (u64, _, &[u8]) = match key {
        "fold" => (
            75,
            "bridge.73",
            include_bytes!("../../../proof/ledger/fold.smt2"),
        ),
        "cycle" => {
            require(
                f["proof"] == fixed["proof"]
                    && f["proof"]["safety"] == "unsat"
                    && f["proof"]["model"] == f["model"]
                    && f["matrix"]["mode"] == 77,
            )?;
            (
                77,
                "bridge.75",
                include_bytes!("../../../proof/ledger/cycle.smt2"),
            )
        }
        _ => return Err("profile".into()),
    };
    require(
        f["v"] == 1
            && f["arms"] == fixed["arms"]
            && f["order"] == "rotate3"
            && f["pairs"] == 31
            && f["limit_bp"] == 300
            && f["retry"] == false
            && f["dispatch"] == false
            && f["matrix"] == fixed["controls"]
            && f["rejected"] == 11
            && f["model"] == hash(model)
            && f["profiles"].as_array().is_some_and(|v| v.len() == 2),
    )?;
    let mut eligible = true;
    for case in 0..2 {
        let profile = &f["profiles"][case];
        require(
            profile["subject"] == fixed["profiles"][case]
                && profile["rows"].as_array().is_some_and(|v| v.len() == 2),
        )?;
        let rows = &profile["rows"];
        require(rows[0]["after"] == rows[1]["after"])?;
        for (k, op) in ["wtn.snapshot", prior].iter().enumerate() {
            let r = &rows[k];
            let (a, g) = metric(r, 0)?;
            let (b, h) = metric(r, 1)?;
            let safe = a && b;
            let gain = safe && (g || h);
            require(
                r["op"] == *op && r["mode"] == mode && r["choice"] == if gain { mode } else { 0 },
            )?;
            for i in 0..2 {
                let before = r["before"][i][0].as_u64().ok_or("before")?;
                let after = r["after"][i][2].as_u64().ok_or("after")?;
                require(r["met_1000x"][i] == (safe && before / after >= 1000))?;
            }
            eligible &= if case == 0 { gain } else { safe };
        }
    }
    require(f["choice"] == if eligible { mode } else { 0 })
}

pub(crate) fn rows(g: &Graph, key: &str) -> Vec<Value> {
    let Some(r) = &g.report else {
        return super::rows(g, false);
    };
    let f = &r[key];
    if f.is_null() {
        return vec![json!(["unbound", key])];
    }
    let mut result = vec![
        json!(["source", r["source"], r["artifacts"][1]]),
        json!([
            "snapshot",
            r["peer"],
            f["arms"],
            f["pairs"],
            f["choice"],
            "no_dispatch"
        ]),
        json!([
            "matrix",
            f["matrix"]["comparisons"],
            if key == "cycle" {
                &f["matrix"]["rejected"]
            } else {
                &f["matrix"]["snapshots"]
            },
            f["model"]
        ]),
        json!([
            "profile",
            "requests",
            "period",
            "metric",
            "wtn",
            f["arms"][1].to_string(),
            f["arms"][2].to_string(),
            "vs_wtn",
            format!("vs_{}", f["arms"][1]),
            "target_wtn_1000x"
        ]),
        json!(["unit", r["paired"]["fields"], ["stable", "no_loss", "gain"]]),
    ];
    if key == "cycle" {
        result.push(json!([
            "proof",
            f["proof"]["lemmas"],
            f["proof"]["mutants"],
            "matrix_rows_rejects"
        ]));
        result.push(json!([
            "bytes",
            "rows",
            "wtn_stdin",
            "compiler_request",
            "bridge_stdin",
            "same_stdout",
            "compile_time_excluded"
        ]));
        for p in f["profiles"].as_array().unwrap() {
            let s = &p["subject"];
            let d = &s[3];
            result.push(json!([s[0], s[1], d[2][0], d[4][0], d[5][0], d[3][0]]));
        }
        for s in f["matrix"]["cases"].as_array().unwrap() {
            result.push(json!([
                s["case"],
                s["rows"],
                s["query_bytes"],
                null,
                s["frame_bytes"],
                s["stdout_bytes"],
                s["stage"]
            ]));
        }
    }
    for case in 0..2 {
        let profile = &f["profiles"][case];
        let t = &profile["subject"];
        let rows = &profile["rows"];
        for i in 0..2 {
            let status = |k: usize| {
                json!([
                    rows[k]["stable"][i],
                    rows[k]["no_loss"][i],
                    rows[k]["gains"][i]
                ])
            };
            result.push(json!([
                t[0],
                t[1],
                t[2],
                r["paired"]["metrics"][i],
                rows[0]["before"][i],
                rows[1]["before"][i],
                rows[0]["after"][i],
                status(0),
                status(1),
                rows[0]["met_1000x"][i]
            ]));
        }
    }
    result
}

#[test]
fn a_tail_regression_blocks_an_otherwise_profitable_fold() {
    let spec: Value = serde_json::from_str(include_str!("../../../src/checks/graph.json")).unwrap();
    let row = |op: &str| {
        json!({"op":op,"mode":75,"choice":75,
        "before":[[100,100,100,0],[100,100,100,0]],"after":[[90,90,90,0],[100,100,100,0]],
        "stable":[true,true],"no_loss":[true,true],"gains":[true,false],
        "median_1000x":[false,false],"met_1000x":[false,false]})
    };
    let profiles = [0, 1].map(|k| {
        json!({"subject":spec["fold"]["profiles"][k],
        "rows":[row("wtn.snapshot"),row("bridge.73")]})
    });
    let mut f = json!({"v":1,"choice":75,"arms":["wtn",73,75],"model":hash(include_bytes!("../../../proof/ledger/fold.smt2")),
        "matrix":spec["fold"]["controls"],"order":"rotate3","pairs":31,"limit_bp":300,
        "dispatch":false,"retry":false,"rejected":11,"profiles":profiles});
    verify("fold", &f).unwrap();
    for (path, wrong) in [
        ("/retry", json!(true)),
        ("/matrix/modes", json!([71, 73])),
        ("/profiles/0/subject/1", json!(1)),
        ("/profiles/1/rows/0/choice", json!(0)),
        ("/profiles/1/rows/0/after/0", json!([50, 50, 50, 0])),
        ("/profiles/0/rows/1/stable/1", json!(false)),
        ("/profiles/0/rows/0/met_1000x/0", json!(true)),
        ("/pairs", json!(30)),
    ] {
        let mut altered = f.clone();
        *altered.pointer_mut(path).unwrap() = wrong;
        assert!(verify("fold", &altered).is_err(), "{path}");
    }
    let tail = &mut f["profiles"][1]["rows"][1];
    tail["before"][1] = json!([99, 99, 99, 0]);
    tail["no_loss"][1] = json!(false);
    tail["choice"] = json!(0);
    assert!(verify("fold", &f).is_err());
    f["choice"] = json!(0);
    verify("fold", &f).unwrap();
}
