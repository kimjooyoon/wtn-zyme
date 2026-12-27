use super::super::columns;
use super::{Episode, Result, Value, check, json, u};
pub(super) fn extend(episodes: &mut Vec<Episode>, v: &Value) -> Result<()> {
    for id in columns::ids() {
        let i = columns::index(v, id).ok_or("delivery_step")?;
        let entry = &v[2][i];
        let s = &entry[0];
        check(s[0] == id && u(&s[3][1])? > 0, "delivery_wtn")?;
        let (metric, _, _, unit) = crate::plan::catalog().items[id].check;
        episodes.push(Episode {
            id,
            test: "wtn-zyme/tests/capabilities/octets.rs",
            references: ["wtn#read", "wtn#reads"],
            measurement: (metric, s[7].as_u64().ok_or("delivery_value")?, unit),
            work: [
                s[6][0].clone(),
                s[6][2].clone(),
                json!([
                    106,
                    s[2],
                    "prepared_71_vs_106",
                    "WTN.MCP.replay_outside_timer",
                    s[3],
                    s[6][1],
                    s[5][2],
                    v[0],
                    v[1]["sha256"],
                    "wait4_child_ns_B"
                ]),
            ],
            calls: [u(&s[4])?; 2],
            bytes: [u(&s[5][0])?, u(&s[5][1])?],
            pairs: columns::points(entry)?,
            blocked: Vec::new(),
        });
    }
    Ok(())
}
