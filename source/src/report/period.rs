use super::{Graph, Result, Value, hash, require};
use wtn_zyme::checks::period::{contract, score};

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
    let expected = score(&p["controls"], &p["trials"]).map_err(|_| "period")?;
    require(
        p.as_object().is_some_and(|o| o.len() == 6)
            && p["score"] == expected
            && p["proof"] == contract()["proof"]
            && p["proof"]["model"] == hash(include_bytes!("../../../proof/ledger/Period.smt2"))
            && p["proof"]["safety"] == "unsat"
            && p["matrix"] == contract()["matrix"]
            && p["matrix"]["source"] == report["peer"][2]
            && p["rejected"] == 14
            && p["controls"][0] == first["subject"]
            && expected["rows"][0]["before"] == first["rows"][0]["before"]
            && expected["rows"][1]["before"] == first["rows"][0]["after"],
    )?;
    measured.extend(KEYS.map(str::to_owned));
    Ok(())
}
