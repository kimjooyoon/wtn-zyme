use super::super::columns;
use super::{Episode, Result, Value, check, json, u};
pub(super) fn extend(episodes: &mut Vec<Episode>, v: &Value) -> Result<()> {
    for id in columns::ids(
        v.get(3).is_some(),
        v.get(6).is_some(),
        v.get(8).is_some(),
        v.get(9).is_some(),
    ) {
        let i = columns::index(v, id).ok_or("delivery_step")?;
        let entry = &v[2][i];
        if v.get(7).is_some() && !v[7][1][i][1].is_null() {
            continue;
        }
        let mode = columns::schedule::mode(v, i);
        let s = &columns::schedule::spec(v, i);
        check(s[0] == id && u(&s[3][1])? > 0, "delivery_wtn")?;
        let item = &crate::plan::catalog().items[id];
        let (metric, _, _, unit) = item.check;
        let (test, references) = match item.family {
            "wtn-zyme#feature_index" => (
                "wtn-zyme/tests/capabilities/findex.rs",
                crate::plan::references(item.family),
            ),
            "wtn-zyme#feature_delta" => (
                "wtn-zyme/tests/capabilities/fdelta.rs",
                crate::plan::references(item.family),
            ),
            "wtn-zyme#crash_replay" => (
                "wtn-zyme/tests/capabilities/crash.rs",
                crate::plan::references(item.family),
            ),
            "wtn-zyme#feedback_resume" => (
                "wtn-zyme/tests/capabilities/resume.rs",
                crate::plan::references(item.family),
            ),
            "wtn-zyme#grant_snapshot" => (
                "wtn-zyme/tests/capabilities/grants.rs",
                ["wtn#read", "deals#input_evidence"],
            ),
            "wtn-zyme#delivery_index" => (
                "wtn-zyme/tests/capabilities/dindex.rs",
                ["wtn#claims", "wtn#reads"],
            ),
            "wtn-zyme#delivery_octets" => (
                "wtn-zyme/tests/capabilities/octets.rs",
                ["wtn#read", "wtn#reads"],
            ),
            "wtn-zyme#evidence_recheck" => (
                "wtn-zyme/tests/capabilities/recheck.rs",
                ["wtn#replay_checks", "wtn#read"],
            ),
            "wtn-zyme#consumption_check" => (
                "wtn-zyme/tests/capabilities/usage.rs",
                ["wtn#usage", "wtn#purchase_receipts"],
            ),
            _ => return Err("delivery_family".into()),
        };
        let restart = columns::restart::family(item.family);
        let lookup = columns::lookup::family(item.family);
        let evidence = if lookup {
            columns::lookup::evidence(v)
        } else if restart {
            columns::restart::evidence(v)
        } else if columns::uses_positions(item.family) {
            json!([
                "payout_positions",
                v[6]["source"]["digest"],
                v[6]["inputs"],
                v[6]["proof"],
                v[6]["events"]
            ])
        } else if item.family == "wtn-zyme#delivery_octets" {
            v[1]["sha256"].clone()
        } else {
            json!([
                "actor_snapshot",
                v[3]["retained"]["digest"],
                v[3]["pages"]["digest"],
                v[3]["proof"]
            ])
        };
        episodes.push(Episode {
            id,
            test,
            references,
            measurement: (
                metric,
                if metric == "query_p95_us" {
                    columns::lookup::p95(&v[9])?
                } else {
                    s[7].as_u64().ok_or("delivery_value")?
                },
                unit,
            ),
            work: [
                s[6][0].clone(),
                s[6][2].clone(),
                json!([
                    mode,
                    s[2],
                    if mode == 110 {
                        "prepared_71_vs_110"
                    } else {
                        "prepared_71_vs_106"
                    },
                    if lookup {
                        "formal.find_checks_outside_timer"
                    } else if restart {
                        "WTN.add_snapshot_MCP+Flow.restore_outside_timer"
                    } else {
                        "WTN.MCP.replay_outside_timer"
                    },
                    s[3],
                    s[6][1],
                    s[5][2],
                    v[0],
                    evidence,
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
