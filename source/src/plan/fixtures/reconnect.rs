use crate::{Result, hash};
use serde_json::{Value, json};

const RECOVERY: &[u8] = include_bytes!("../../../../proof/ledger/Recovery.smt2");
const PAYOUT: &[u8] = include_bytes!("../../../../proof/ledger/Payout.smt2");
const FENCE: &[u8] = include_bytes!("../../../../proof/ledger/Fence.smt2");
const SUPPLY: &str = include_str!("../../../../ci/supply.json");

fn width(v: &Value, n: usize) -> bool {
    v.as_array().is_some_and(|a| a.len() == n)
}

fn hex(s: &str, n: usize) -> bool {
    s.len() == n
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn digest(v: &Value) -> bool {
    v.as_str().is_some_and(|s| hex(s, 64))
}

fn identity(r: &Value, reference: &Value) -> bool {
    let s = &r["source"];
    let a = &r["artifact"];
    let Some(attempt) = s[2].as_u64().filter(|n| *n > 0) else {
        return false;
    };
    width(s, 3)
        && s[0].as_str().is_some_and(|pin| hex(pin, 40))
        && s[1].as_u64().is_some_and(|n| n > 0)
        && width(a, 3)
        && a[0].as_u64().is_some_and(|n| n > 0)
        && a[1]
            .as_str()
            .and_then(|v| v.strip_prefix("sha256:"))
            .is_some_and(|v| hex(v, 64))
        && ["z0", "z1", "l0", "l1"]
            .iter()
            .any(|job| a[2] == format!("z5-{job}-{attempt}"))
        && width(reference, 2)
        && &r["reference"] == reference
        && digest(&r["wtn"])
}

fn case(c: &Value, version: usize) -> bool {
    let states = &c[3];
    width(c, 4)
        && c[0] == version
        && digest(&c[1])
        && c[2] == 79
        && width(states, 3)
        && (0_usize..3).all(|i| {
            let row = &states[i];
            width(row, 4)
                && row[0] == if i == 2 { "paid" } else { "not_paid" }
                && row[1] == i
                && digest(&row[2])
                && digest(&row[3])
                && (0..i).all(|j| states[j][2] != row[2] && states[j][3] != row[3])
        })
}

fn selection(r: &Value) -> bool {
    let cases = &r["cases"];
    r["proof"] == hash(RECOVERY)
        && r["graph"] == json!([750, 751, 752, 753])
        && r["scope"] == "read_selection"
        && r["shape"] == json!([4, 5, 5, 6, 3])
        && r["route"] == json!(["hold", "receipts", "earnings"])
        && r["counts"] == json!([1672, 32, 96])
        && width(cases, 2)
        && case(&cases[0], 1)
        && case(&cases[1], 2)
        && cases[0][1] != cases[1][1]
}

fn view(v: &Value, paid: usize) -> bool {
    let (Some(source), Some(summary)) = (v[3].as_u64(), v[4].as_u64()) else {
        return false;
    };
    width(v, 5)
        && v[0] == paid
        && v[1] == usize::from(paid > 0)
        && v[2] == json!([paid * 5, paid, paid * 4, 0, paid * 4])
        && (1..=384).contains(&summary)
        && summary < source
        && source <= 256_000_000_000
}

fn payout(p: &Value) -> bool {
    let views = &p["views"];
    p.as_object().is_some_and(|m| m.len() == 7)
        && p["proof"] == hash(PAYOUT)
        && p["graph"] == json!([761, 762, 763])
        && p["scope"] == "observed_payouts"
        && p["columns"]
            == json!([
                "paid",
                "unique",
                "gross_fee_net_free_earned",
                "source_B",
                "summary_B"
            ])
        && p["authority"] == json!([])
        && p["promote"] == false
        && width(views, 2)
        && (0_usize..2).all(|i| width(&views[i], 3) && (0..3).all(|n| view(&views[i][n], n)))
}

fn fence(f: &Value) -> bool {
    f == &json!({
        "proof":hash(FENCE),"graph":[768,769,770],"scope":"checked_receipt_and_two_replays",
        "diagnostics":24,"confirmations":24,"reads":24,"held":72,
        "retry":false,"authority":[],"promote":false
    })
}

pub(super) fn map(receipt: &Value) -> Result<Value> {
    let supply: Value = serde_json::from_str(SUPPLY)?;
    if receipt["v"] != 1
        || receipt["synthetic"] != true
        || receipt["retry"] != false
        || receipt["dispatch"] != false
        || receipt.get("promote").is_some()
        || receipt.get("authority").is_some()
        || !identity(receipt, &supply["selected"]["source"][1])
    {
        return Err("reconnect_identity".into());
    }
    if !selection(receipt) {
        return Err("reconnect_selection".into());
    }
    let p = &receipt["payout"];
    let f = &receipt["fence"];
    if !payout(p) {
        return Err("reconnect_payout".into());
    }
    if !fence(f) {
        return Err("reconnect_fence".into());
    }
    Ok(json!({
        "v":1,"synthetic":true,"dispatch":false,"retry":false,"promote":false,"authority":[],
        "reference":receipt["reference"],"wtn":receipt["wtn"],
        "source":receipt["source"],"artifact":receipt["artifact"],
        "matched":[
            "wtn-zyme#recovery_step.review_recovery_capsule",
            "wtn-zyme#recovery_step.recovery_query_selector",
            "wtn-zyme#recovery_step.uncertain_action_filter",
            "wtn-zyme#recovery_step.receipt_revision_join",
            "wtn-zyme#recovery_step.receipt_position_expansion",
            "wtn-zyme#recovery_step.payment_term_reconciliation",
            "wtn-zyme#recovery_step.post_payment_error_split",
            "wtn-zyme#recovery_step.recovery_replay_guard",
            "wtn-zyme#recovery_step.recovery_quarantine"
        ],
        "missing":["wtn-zyme#recovery_step.receipt_scope_match"],
        "indirect":[751,"review_bound"],
        "evidence":[
            [receipt["scope"],[750,752,753],receipt["route"],receipt["counts"]],
            [p["scope"],p["graph"],{"versions":[1,2],"paid":[0,1,2]}],
            [f["scope"],f["graph"],{"diagnostics":f["diagnostics"],"confirmations":f["confirmations"],
                "reads":f["reads"],"held":f["held"]}]
        ],
        "limits":["synthetic_wtn_inputs","task_execution_only","no_direct_task_parity","no_timing"]
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_controls() {
        let states: Vec<_> = (0..3)
            .map(|n| {
                json!([
                    if n == 2 { "paid" } else { "not_paid" },
                    n,
                    hash(&[n]),
                    hash(&[n, 1])
                ])
            })
            .collect();
        let mut row = json!([1, hash(b"request"), 79, states]);
        assert!(case(&row, 1));
        assert!(!case(&row, 2));
        row[3][2][3] = row[3][1][3].clone();
        assert!(!case(&row, 1));
        let mut paid = json!([2, 1, [10, 2, 8, 0, 8], 399, 177]);
        assert!(view(&paid, 2));
        for bad in [json!([10, 1, 9, 0, 9]), json!([10, 2, 8, 1, 7])] {
            paid[2] = bad;
            assert!(!view(&paid, 2));
        }
    }

    #[test]
    fn fence_evidence_cannot_change_scope() {
        let checked = json!({
            "proof":hash(FENCE),"graph":[768,769,770],"scope":"checked_receipt_and_two_replays",
            "diagnostics":24,"confirmations":24,"reads":24,"held":72,
            "retry":false,"authority":[],"promote":false
        });
        assert!(fence(&checked));
        for (key, replacement) in [
            ("proof", json!(hash(PAYOUT))),
            ("graph", json!([768, 769, 751])),
            ("scope", json!("read_selection")),
            ("held", json!(71)),
            ("retry", json!(true)),
            ("promote", json!(true)),
        ] {
            let mut changed = checked.clone();
            changed[key] = replacement;
            assert!(!fence(&changed));
        }
    }
}
