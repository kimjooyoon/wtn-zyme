mod fundguard {
    use super::covplan::{invoke, reject, vector};
    use super::*;

    use sha2::{Digest, Sha256};
    fn header() -> Value {
        json!([5, 7, 0, 0, 4, 57, 1, 57])
    }
    fn pages() -> Value {
        json!([[5, 7, 0, [[1, 7, 0, 0, 0], [2, 9, 1, 60, 20]], 0]])
    }
    fn fresh_args() -> Value {
        json!([7, 11, [], header(), pages()])
    }
    fn preflight() -> Value {
        let seal = hex::encode(Sha256::digest(
            serde_json::to_vec(&json!(["fund/1", fresh_args()])).unwrap(),
        ));
        json!({"code":"eligible","next":"host_review","pin":seal})
    }
    fn packet(args: Value) -> Value {
        let mut all = vec![preflight()];
        all.extend(args.as_array().unwrap().iter().cloned());
        Value::Array(all)
    }
    #[test]
    fn fund_examples() {
        let reserved = json!([5, 7, 1, 0, 4, 57, 2, 70]);
        vector(
            141,
            "fund_shortlist",
            json!([7, [header(), [6, 7, 0, 8, 4, 2, 2, 90]], 50]),
            json!({"ranked":[[5,57]],"skipped":[[6,"maker_refused"]]}),
        );
        vector(
            142,
            "fund_consensus",
            json!([header(), [[2, 4, 57, 0]]]),
            json!(["common", 4, 57, 0]),
        );
        vector(
            143,
            "fund_action",
            json!([7, reserved, 3, 5, [7, 18]]),
            json!("review_right"),
        );
        vector(
            144,
            "fund_request",
            json!([7, 5, 11, [[7, 11, 5, 18]]]),
            json!(["prior", 18]),
        );
        vector(
            145,
            "fund_balance",
            json!([7, reserved, [7, [2, 3]], [[3, "paid"], [2, "offered"]]]),
            json!([70, [2]]),
        );
        vector(
            146,
            "fund_topup",
            json!([77, pages()[0][3]]),
            json!([57, 20, 22]),
        );
        vector(147, "fund_gate", json!([7, 7, 7]), json!("detail"));
        vector(
            148,
            "fund_options",
            json!([header(), pages(), [[7, [4]], [9, [4]], [8, [3]]]]),
            json!({"options":[7],"blocked":[[9,"maker_refused"],[8,"proof_missing"]]}),
        );
        vector(149, "fund_advice", fresh_args(), preflight());
        vector(
            150,
            "fund_packet",
            packet(fresh_args()),
            json!({"unsigned":[7,11,header(),preflight()["pin"]],"write":false}),
        );
    }

    #[test]
    fn eighty_maker_target_and_ownership_combinations_preserve_native_priority() {
        let mut cases = 0;
        for (role, rows) in [
            json!([[1, 7, 1, 60, 40]]),
            json!([[1, 7, 0, 0, 0], [2, 9, 1, 60, 1]]),
            json!([[1, 9, 1, 60, 1]]),
            json!([[1, 7, 0, 0, 0], [2, 7, 1, 60, 1]]),
        ]
        .into_iter()
        .enumerate()
        {
            for named in [0, 7, 8, 9, 12] {
                for target in [1, 56, 57, 58] {
                    let summary = json!([5, 7, 0, named, 4, target, 1, 57]);
                    let page = json!([[5, 7, 0, rows, 0]]);
                    let possible = named == 0 || named == 7;
                    let expected = if !possible {
                        "maker_refused"
                    } else if target > 57 {
                        "below_target"
                    } else if matches!(role, 0 | 3) {
                        "maker_refused"
                    } else {
                        "eligible"
                    };
                    let advice = invoke("fund_advice", json!([7, 1, [], summary, page]));
                    assert_eq!(advice["code"], expected);
                    assert_eq!(advice.get("pin").is_some(), expected == "eligible");
                    let ranked = invoke("fund_shortlist", json!([7, [summary], 57]));
                    assert_eq!(
                        ranked["ranked"].as_array().unwrap().len(),
                        usize::from(possible && target <= 57)
                    );
                    cases += 1;
                }
            }
        }
        assert_eq!(cases, 80);
    }

    #[test]
    fn prior_requests_are_maker_scoped_and_checked_before_current_eligibility() {
        let closed = json!([5, 7, 2, 8, 4, 100, 0, 0]);
        let q = |prior| invoke("fund_advice", json!([7, 11, prior, closed, null]));
        assert_eq!(q(json!([[7, 11, 6, 18]]))["code"], "request_reused");
        assert_eq!(q(json!([[7, 11, 5, 18]]))["code"], "prior");
        assert_eq!(q(json!([[8, 11, 5, 18]]))["code"], "fund_closed");
        assert_eq!(q(json!([[null, 11, 5, 18]]))["code"], "unknown");
        assert_eq!(
            invoke("fund_request", json!([7, 5, 11, [[8, 11, 5, 18]]])),
            json!(["fresh", null])
        );
        reject(
            "fund_request",
            json!([7, 5, 11, [[7, 11, 5, 18], [7, 11, 6, 20]]]),
        );
        for state in [1, 3] {
            let right = json!([5, 7, state, 7, 4, 57, 2, 80]);
            let response = invoke("fund_advice", json!([7, 11, [], right, null]));
            assert_eq!(response["code"], "fund_reserved");
            assert_eq!(
                invoke("fund_action", json!([7, right, 10, 10, [7, 11]])),
                "review_right"
            );
            let pending = if state == 1 { json!([1]) } else { json!([]) };
            assert_eq!(
                invoke(
                    "fund_balance",
                    json!([7, right, [7, [1, 2]], [[1, "offered"], [2, "expired"]]])
                ),
                json!([80, pending])
            );
            assert_eq!(
                invoke(
                    "fund_balance",
                    json!([7, right, [7, [1, 2]], [[2, "paid"]]])
                ),
                json!(["refresh"])
            );
        }
        for day in [9, 10, 11] {
            let response = invoke("fund_action", json!([7, header(), day, 10, null]));
            assert_eq!(response, if day < 10 { "inspect" } else { "skip" });
        }
    }

    #[test]
    fn consensus_requires_all_members_and_current_designation() {
        let mut h = header();
        h[6] = 2.into();
        for changed in [
            json!([2, 5, 57, 0]),
            json!([2, 4, 58, 0]),
            json!([2, 4, 57, 7]),
            json!([2, null, 57, 0]),
        ] {
            assert_eq!(
                invoke("fund_consensus", json!([h, [[1, 4, 57, 0], changed]])),
                json!(["refresh"])
            );
        }
        reject("fund_consensus", json!([h, [[1, 4, 57, 0], [1, 4, 57, 0]]]));
        assert_eq!(invoke("fund_gate", json!([7, 0, null])), "detail");
        assert_eq!(invoke("fund_gate", json!([7, 8, 8])), "maker_refused");
        assert_eq!(invoke("fund_gate", json!([7, 7, 8])), "maker_refused");
        for args in [json!([null, 0, 7]), json!([7, null, 7])] {
            assert_eq!(invoke("fund_gate", args), "unknown");
        }
        reject("fund_gate", json!([0, 7, 7]));
    }

    #[test]
    fn smallest_top_up_brackets_every_fee_step_without_free_credit() {
        for gap in [0u64, 1, 18, 19, 20, 21, 37, 38, 39, 40, 949_999_943] {
            let q = invoke(
                "fund_topup",
                json!([57 + gap, [[1, 7, 1, 60, 999], [2, 8, 0, 200, 300]]]),
            );
            assert_eq!(q[0], 57);
            assert_eq!(q[1], gap);
            let n = q[2].as_u64().unwrap();
            assert!(n <= 1_000_000_000 && n * 19 / 20 >= gap);
            assert!(n == 0 || (n - 1) * 19 / 20 < gap);
        }
        let large = invoke("fund_topup", json!([1_000_000_000, [[1, 7, 0, 0, 0]]]));
        assert_eq!(large, json!([0, 1_000_000_000, null]));
        reject("fund_topup", json!([0, [[1, 7, 1, 60, 0]]]));
    }

    #[test]
    fn an_ambiguous_or_self_paid_subject_cannot_pass_via_an_alias() {
        let caps = json!([[7, [4]], [8, null], [null, [4]]]);
        for payer in [json!(7), Value::Null] {
            let page = json!([[5, 7, 0, [[1, payer, 1, 60, 0]], 0]]);
            let matches = invoke("fund_options", json!([header(), page, caps]));
            assert_eq!(matches["options"], json!([]));
            let advice = invoke("fund_advice", json!([7, 11, [], header(), page]));
            assert_eq!(
                advice["code"],
                if payer.is_null() {
                    "unknown"
                } else {
                    "maker_refused"
                }
            );
        }
        reject(
            "fund_options",
            json!([header(), pages(), [[7, [4]], [7, [4]]]]),
        );
    }

    #[test]
    fn prior_review_is_invalid_after_any_scope_or_evidence_change() {
        let original = fresh_args();
        for (field, replacement) in [(0, 8), (1, 12)] {
            let mut args = original.clone();
            args[field] = replacement.into();
            assert_eq!(
                invoke("fund_packet", packet(args)),
                json!({"refresh":true,"write":false})
            );
        }
        for col in [3, 4, 5, 6, 7] {
            let mut args = original.clone();
            args[3][col] = if col == 6 { 2.into() } else { 1.into() };
            assert_eq!(invoke("fund_packet", packet(args))["refresh"], true);
        }
        let mut changed = original.clone();
        changed[4][0][3][1][1] = 7.into();
        assert_eq!(invoke("fund_packet", packet(changed))["refresh"], true);
        let mut partial = original.clone();
        partial[4][0][4] = 3.into();
        assert_eq!(invoke("fund_advice", partial.clone())["code"], "unknown");
        assert_eq!(invoke("fund_packet", packet(partial))["refresh"], true);
        let mut wrong = original;
        wrong[4][0][1] = 8.into();
        reject("fund_advice", wrong);
    }
}
