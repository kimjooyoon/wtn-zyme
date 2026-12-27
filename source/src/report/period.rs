use super::{Graph, Result, Value, hash, require};
use wtn_zyme::checks::period::{contract, score_for_profile};

const KEYS: [&str; 4] = [
    "wtn-zyme#period_reads",
    "wtn-zyme#wtn_snapshot_period",
    "wtn-zyme#period_window",
    "wtn-zyme#period_costs",
];

pub(super) fn attach(g: &Graph, report: &Value, measured: &mut Vec<String>) -> Result<()> {
    let keys = KEYS.map(|key| g.data.nodes.contains(key));
    if keys == [false; 4] {
        return require(report.get("period").is_none());
    }
    require(keys == [true; 4] && g.data.nodes.contains(super::fold::CYCLE))?;
    let p = &report["period"];
    let first = &report["cycle"]["profiles"][0];
    let expected = score_for_profile(&p["controls"], &p["trials"], first).map_err(|_| "period")?;
    require(
        p.as_object().is_some_and(|o| o.len() == 6)
            && p["score"] == expected
            && p["proof"] == contract()["proof"]
            && p["proof"]["model"] == hash(include_bytes!("../../../proof/ledger/Period.smt2"))
            && p["proof"]["safety"] == "unsat"
            && p["matrix"] == contract()["matrix"]
            && p["matrix"]["source"] == report["peer"][2]
            && p["rejected"] == 14,
    )?;
    measured.extend(KEYS.map(str::to_owned));
    Ok(())
}

#[test]
fn a_consistent_cycle_still_needs_the_observed_bridge_75_median() {
    use super::{fold, json};
    use wtn_zyme::checks::period::score;

    let spec: Value = serde_json::from_str(include_str!("../../../src/checks/graph.json")).unwrap();
    let peers: Value = serde_json::from_str(include_str!("../../../ci/peers.json")).unwrap();
    let cycle = &spec["cycle"];
    let samples: Vec<_> = (0..31)
        .map(|i| {
            json!([
                i,
                i % 3,
                [[200, 100], [120 + usize::from(i == 30), 100], [100, 100]]
            ])
        })
        .collect();
    let controls = json!([cycle["profiles"][0], samples]);
    let pairs: Vec<_> = (0..31)
        .map(|i| json!([i, i % 2, [[40, 80], [40, 90]]]))
        .collect();
    let trials = json!([contract()["witness"], pairs]);
    let row = |op: &str, elapsed: Value| {
        json!({"op":op,"mode":77,"choice":77,
            "before":[elapsed,[100,100,100,0]],"after":[[100,100,100,0],[100,100,100,0]],
            "stable":[true,true],"no_loss":[true,true],"gains":[true,false],
            "median_1000x":[false,false],"met_1000x":[false,false]})
    };
    let rows = [
        row("wtn.snapshot", json!([200, 200, 200, 0])),
        row("bridge.75", json!([120, 120, 121, 84])),
    ];
    let profiles = [0, 1].map(|k| json!({"subject":cycle["profiles"][k],"rows":rows}));
    let mut report = json!({
        "peer":peers[0],
        "cycle":{"v":1,"arms":cycle["arms"],"proof":cycle["proof"],"model":cycle["proof"]["model"],
            "matrix":cycle["controls"],"rejected":11,"order":"rotate3","pairs":31,"limit_bp":300,
            "retry":false,"dispatch":false,"profiles":profiles,"choice":77},
        "period":{"controls":controls,"trials":trials,"score":score(&controls,&trials).unwrap(),
            "matrix":contract()["matrix"],"proof":contract()["proof"],"rejected":14}
    });
    let mut g = Graph::default();
    g.data.nodes.extend(KEYS.map(str::to_owned));
    g.data.nodes.insert(fold::CYCLE.to_owned());
    let mut measured = vec![];
    fold::verify("cycle", &report["cycle"]).unwrap();
    attach(&g, &report, &mut measured).unwrap();
    assert_eq!(measured, KEYS);
    measured.clear();
    report["cycle"]["profiles"][0]["rows"][1]["before"][0][1] = json!(121);
    fold::verify("cycle", &report["cycle"]).unwrap();
    assert!(attach(&g, &report, &mut measured).is_err());
    assert!(measured.is_empty());
}
