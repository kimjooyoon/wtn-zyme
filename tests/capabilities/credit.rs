use super::{all, fresh};
use serde_json::json;
use wtn_zyme::{Agent, credit::history, readback::Op::*};

const BUDGET: [u64; 5] = [1, 100, 200, 2, 285];
const ROW: [u64; 7] = [1, 2, 2, 3, 1, 1, 31];

#[test]
fn changes_never_reprice_or_resubmit_the_original() {
    let ops = [
        Fix(1, 0),
        Mark(0, 1),
        Read(0),
        Dispute(2, 1),
        Read(0),
        Mark(0, 1),
        Read(0),
        Reopen(1),
        Confirm(2),
        Read(0),
        Resolve(3, 1, 2, 3),
        Resolve(3, 1, 2, 3),
        Mark(0, 1),
        Read(0),
    ];
    let h = history(BUDGET, &[], ROW, &ops).unwrap();
    assert_eq!(h.amounts(), Some([100, 5, 95]));
    assert_eq!(h.view(0), Some(json!([1, 1, "same"])));
    assert_eq!(h.view(8), Some(json!([1, 2, "pending"])));
    assert_eq!(h.view(14), Some(json!([1, 3, "superseded"])));
    assert_eq!(h.view(15), None);
    assert_eq!(h.fix(0), None);
    assert_eq!(h.fix(3), Some(json!([1, 1, 1, "none"])));
    assert_eq!(h.fix(5), None);
    assert_eq!(h.fix(7), Some(json!([1, 1, 2, "open"])));
    assert_eq!(h.fix(10), None);
    assert_eq!(h.fix(14), Some(json!([1, 3, 3, "resolved"])));
    assert_eq!(h.steps()[11].code, b'=');
    for end in 1..=ops.len() {
        let prefix = history(BUDGET, &[], ROW, &ops[..end]).unwrap();
        assert_eq!(prefix.steps(), &h.steps()[..end]);
        assert_eq!(prefix.amounts(), h.amounts());
        assert_eq!(prefix.preview()["balance_delta"], 0);
        assert_eq!(prefix.preview()["repeat"], "prior");
    }
}

#[test]
fn refusal_has_no_original_and_never_infers_a_second_attempt() {
    for (prior, policy, row, reason) in [
        (vec![[1, 7, 4, 100]], BUDGET, ROW, "prior"),
        (vec![[7, 2, 4, 100]], BUDGET, ROW, "prior"),
        (vec![], [1, 100, 200, 2, 99], ROW, "limit"),
        (vec![], [1, 100, 99, 2, 285], ROW, "limit"),
        (vec![], BUDGET, [1, 2, 1, 3, 1, 1, 31], "hold"),
        (vec![[1, 7, 4, 100]], BUDGET, [1, 2, 2, 3, 1, 1, 0], "hold"),
    ] {
        let h = history(policy, &prior, row, &[Fix(1, 0), Mark(0, 1), Read(0)]).unwrap();
        assert_eq!(h.preview()["first"], reason);
        assert!(h.preview()["repeat"].is_null());
        assert!(h.amounts().is_none() && h.view(0).is_none() && h.steps().is_empty());
    }
    assert!(history(BUDGET, &[], ROW, &[]).is_err());
    assert!(history(BUDGET, &[], ROW, &[Read(0); 257]).is_err());
    assert!(
        history(
            BUDGET,
            &[[7, 3, 4, u64::MAX], [8, 4, 5, 1]],
            ROW,
            &[Read(0)]
        )
        .is_err()
    );
    assert!(
        Agent::preview_task(
            &json!("credit_history"),
            &json!([BUDGET, [], ROW, [[0, 1, 0], [7, 64]]])
        )
        .is_err()
    );
}

#[test]
fn graph_and_executable_example_have_a_bounded_read_only_answer() {
    let mut a = fresh();
    let key = "reward.credit_history";
    assert_eq!(
        all(
            &mut a,
            json!([
                "guard",
                key,
                "uses",
                "reward.discovery_order",
                key,
                "uses",
                "reward.receipt_log",
                key,
                "excludes",
                "retry_uncertain_write",
                key,
                "checked_by",
                "proof/credit/Frozen.lean"
            ])
        ),
        [json!([1, 4])]
    );
    let mut run = |task: &str, args| {
        let page =
            a.tool(&json!({"call":"task","args":["run",task,args],"tokens":512,"remaining":2048}));
        assert!(
            page.to_string().len() <= 512 && page.get("next").is_none(),
            "{page}"
        );
        let r = &page["data"][0];
        assert_eq!(r["authority"], "none", "{page}");
        assert_eq!(r["dispatch"], false);
        r["preview"].clone()
    };
    let p = run("receipt_ir", json!([5]));
    let r = run("credit_history", p["example"].clone());
    assert_eq!(r["first"], "would_record");
    assert_eq!(r["repeat"], "prior");
    assert_eq!(r["gross_fee_net"], json!([100, 5, 95]));
    assert_eq!(r["fix"], json!([1, 1, 2, "open"]));
    assert_eq!(r["balance_delta"], 0);
    assert_eq!(r["retry"], false);
    assert!(
        r["native_credit"].is_null() && r["holder_control"].is_null() && r["current"].is_null()
    );
}
