mod refine {
    use super::gatereview::{case, invalid, preview, sha};
    use super::*;

    fn checks() -> Value {
        json!([
            ["balance", 7, "visible", ["value", 9]],
            ["balance", 7, "missing", ["missing"]],
            ["balance", 7, "hidden", ["hidden"]],
            ["balance", 7, "stale", ["refresh"]]
        ])
    }

    fn snapshot() -> Value {
        json!([2, [[7, true, 9, 0], [8, false, 100, 30]]])
    }

    fn base() -> Value {
        json!([2, 9, 0])
    }
    fn events() -> Value {
        json!([[1, 2, 5], [2, 2, 5], [0, 3, 0]])
    }

    fn checkpoints() -> (Vec<Value>, Vec<Value>) {
        let initial = base();
        let mut digest = sha(json!(["zyme.refine", 1, initial]));
        let mut cuts = vec![json!([0, initial, digest])];
        let mut steps = Vec::new();
        let after = json!([3, 4, 5]);
        for (i, cmd) in events().as_array().unwrap().iter().enumerate() {
            steps.push(json!([i + 1, digest, true, after]));
            digest = sha(json!([digest, cmd, true, after]));
            cuts.push(json!([i + 1, after, digest]));
        }
        (cuts, steps)
    }

    #[test]
    fn ledger_vectors_link_the_same_snapshot_debit_replay_and_read() {
        case(
            191,
            "lr_frontier",
            json!([base(), ["balance"], [7], checks()]),
            json!([10000, [], 0]),
        );
        let seal = sha(json!(["zyme.read", 1, 2, 7, ["balance"], [9]]));
        let projection = json!([2, 7, ["balance"], [9], seal]);
        case(
            192,
            "lr_project",
            json!([snapshot(), 7, ["balance"]]),
            projection.clone(),
        );
        case(
            193,
            "lr_query",
            json!([projection, [2, 7, "balance"], 2]),
            json!(["value", 9]),
        );
        let (a, b, c, d) = (
            "a".repeat(64),
            "b".repeat(64),
            "c".repeat(64),
            "d".repeat(64),
        );
        case(
            194,
            "lr_pure",
            json!([
                [a, b, c],
                [
                    [7, "cache_read", [a, b, d]],
                    [8, "read", [a, d, c]],
                    [9, "debit", [a, b, c]]
                ]
            ]),
            json!([[7], [[8, "permissions"], [9, "effect"]]]),
        );
        let read = json!(["revision", "balance"]);
        let write = json!(["revision", "balance", "last"]);
        case(
            195,
            "lr_footprint",
            json!([[1, 2, 5]]),
            json!([
                read,
                write,
                [
                    ["stale", ["revision"], []],
                    ["balance", read, []],
                    ["success", read, write]
                ]
            ]),
        );
        case(
            196,
            "lr_conflicts",
            json!([[1, 2, 5], 4, [[3, ["balance"]], [4, ["last"]]]]),
            json!(["review", ["balance", "last"], null]),
        );
        case(
            197,
            "lr_capacity",
            json!([
                7,
                20,
                [
                    [1, 7, "cancelled", 3, false],
                    [2, 7, "offer", 5, true],
                    [3, 7, "transfer", 15, false],
                    [4, 8, "offer", 9, false]
                ]
            ]),
            json!([11, 9, 0]),
        );
        case(
            198,
            "lr_atomic",
            json!([base(), events()]),
            json!(["post", [3, 4, 5]]),
        );
        let (cuts, steps) = checkpoints();
        let mut bad = cuts[3].clone();
        bad[2] = json!("f".repeat(64));
        case(
            199,
            "lr_checkpoint",
            json!([base(), events(), [cuts[1], bad]]),
            json!([cuts[1], [[2, 2, 5], [0, 3, 0]], cuts[3]]),
        );
        case(
            200,
            "lr_induct",
            json!([base(), events(), cuts[0], &steps[..1], &steps[1..]]),
            json!(["covered", cuts[3], null]),
        );
    }

    #[test]
    fn loss_of_each_class_or_a_mismatched_reply_keeps_a_read_uncovered() {
        for i in 0..4 {
            let mut seen = checks();
            let removed = seen.as_array_mut().unwrap().remove(i);
            let v = preview("lr_frontier", json!([base(), ["balance"], [7], seen]));
            assert_eq!(v, json!([7500, [["balance", 7, removed[2]]], 0]));
        }
        for (reply, wrong) in [
            (json!(["unknown"]), 0),
            (json!(["missing"]), 1),
            (json!(["value", 10]), 1),
        ] {
            let mut cases = checks();
            cases[0][3] = reply;
            assert_eq!(
                preview("lr_frontier", json!([base(), ["balance"], [7], cases])),
                json!([7500, [["balance", 7, "visible"]], wrong])
            );
        }
        invalid(
            "lr_frontier",
            json!([base(), ["balance"], [7], [checks()[0], checks()[0]]]),
        );
    }

    #[test]
    fn hidden_absent_and_stale_replies_are_distinct_and_minimal() {
        for (key, want) in [
            (7, json!(["value", 9])),
            (8, json!(["hidden"])),
            (9, json!(["missing"])),
        ] {
            let v = preview("lr_project", json!([snapshot(), key, ["balance"]]));
            assert!(!v.to_string().contains("[100,30]"));
            assert_eq!(
                preview("lr_query", json!([v, [2, key, "balance"], 2])),
                want
            );
            for (kind, head, who) in [("balance", 3, key), ("last", 2, key), ("balance", 2, 11)] {
                assert_eq!(
                    preview("lr_query", json!([v, [2, who, kind], head])),
                    json!(["refresh"])
                );
            }
        }
        let mut v = preview("lr_project", json!([snapshot(), 7, ["balance", "last"]]));
        v[3][0] = json!(10);
        assert_eq!(
            preview("lr_query", json!([v, [2, 7, "balance"], 2])),
            json!(["refresh"])
        );
        invalid("lr_project", json!([snapshot(), 7, ["last", "last"]]));
        invalid("lr_query", json!([v, [2, 7, "private"], 2]));
    }

    #[test]
    fn reads_exclude_disguised_mutation_cache_drift_and_unknown_poststate() {
        let a = "a".repeat(64);
        let b = "b".repeat(64);
        let rows = json!([
            [1, "read", [a, a, a]],
            [2, "cache_read", [b, a, a]],
            [3, "read", [a, a, b]],
            [4, "read", null],
            [5, "replay", [a, a, a]]
        ]);
        assert_eq!(
            preview("lr_pure", json!([[a, a, a], rows])),
            json!([
                [1],
                [[2, "ledger"], [3, "cache"], [4, "unknown"], [5, "effect"]]
            ])
        );
        invalid(
            "lr_pure",
            json!([[a, a, a], [[1, "read", [a, a, "B".repeat(64)]]]]),
        );
    }

    #[test]
    fn every_atomic_rejection_rolls_back_and_replay_never_debits_twice() {
        for (i, bad, reason) in [
            (0, json!([1, 2, 10]), "balance"),
            (1, json!([2, 2, 4]), "receipt"),
            (2, json!([0, 2, 0]), "stale"),
        ] {
            let mut seq = events();
            seq[i] = bad;
            assert_eq!(
                preview("lr_atomic", json!([base(), seq])),
                json!(["blocked", i, base(), reason])
            );
        }
        for (event, expected) in [
            (json!([0, 2, 0]), json!(["post", base()])),
            (json!([1, 2, 9]), json!(["post", [3, 0, 9]])),
            (json!([2, 0, 1]), json!(["blocked", 0, base(), "stale"])),
        ] {
            assert_eq!(preview("lr_atomic", json!([base(), [event]])), expected);
        }
        let mut seq = vec![json!([2, 2, 5]); 64];
        seq[0] = json!([1, 2, 5]);
        assert_eq!(
            preview("lr_atomic", json!([base(), seq])),
            json!(["post", [3, 4, 5]])
        );
        seq.push(json!([0, 3, 0]));
        invalid("lr_atomic", json!([base(), seq]));
        invalid("lr_atomic", json!([base(), [[1, 2, 12], [0, 2, 1]]]));
    }

    #[test]
    fn footprint_covers_both_guard_refusals_and_disjoint_writes_still_require_review() {
        let replay = preview("lr_footprint", json!([[2, 2, 5]]));
        assert_eq!(replay[0], json!(["revision", "last"]));
        assert_eq!(replay[1], json!([]));
        assert_eq!(replay[2][1], json!(["receipt", ["revision", "last"], []]));
        assert_eq!(
            preview("lr_conflicts", json!([[0, 2, 0], 3, [[3, ["last"]]]])),
            json!(["review", [], null])
        );
        assert_eq!(
            preview("lr_conflicts", json!([[2, 2, 5], 3, []])),
            json!(["current", [], null])
        );
        assert_eq!(
            preview("lr_conflicts", json!([[1, 2, 1], 4, [[4, ["revision"]]]])),
            json!(["gap", ["revision"], 3])
        );
        invalid("lr_footprint", json!([[1, 1, 0]]));
        invalid(
            "lr_conflicts",
            json!([[1, 1, 1], 2, [[2, ["balance"]], [2, ["last"]]]]),
        );
    }

    #[test]
    fn past_cancelled_stakes_cannot_wrap_into_capacity() {
        let mut rows = (1..=256)
            .map(|i| json!([i, 7, "cancelled", 1_000_000_000, false]))
            .collect::<Vec<_>>();
        assert_eq!(
            preview("lr_capacity", json!([7, 1_000_000_000, rows])),
            json!([512_000_000_000u64, 0, 511_000_000_000u64])
        );
        rows.push(json!([257, 7, "offer", 1, true]));
        invalid("lr_capacity", json!([7, 100, rows]));
        invalid(
            "lr_capacity",
            json!([7, 10, [[1, 7, "transfer", 1_000_000_001, true]]]),
        );
    }

    #[test]
    fn a_missing_base_rejected_mutation_or_foreign_receipt_stops_exactly_at_the_gap() {
        let (cuts, steps) = checkpoints();
        assert_eq!(
            preview("lr_induct", json!([base(), events(), null, steps, []])),
            json!(["missing", null, "base"])
        );
        assert_eq!(
            preview(
                "lr_induct",
                json!([base(), events(), cuts[0], [steps[0]], [steps[2]]])
            ),
            json!(["missing", cuts[1], 2])
        );
        let mut forged = steps.clone();
        forged[1][1] = cuts[0][2].clone();
        assert_eq!(
            preview("lr_induct", json!([base(), events(), cuts[0], [], forged])),
            json!(["counterexample", cuts[1], 2])
        );
        for (pos, wrong) in [(0, json!(4)), (1, json!(5)), (2, json!(4))] {
            let mut changed = cuts[3].clone();
            changed[1][pos] = wrong;
            assert_eq!(
                preview(
                    "lr_checkpoint",
                    json!([base(), events(), [changed, cuts[1]]])
                )[0],
                cuts[1]
            );
        }
        let refusal = json!([[1, 2, 10]]);
        let rejected = preview("lr_checkpoint", json!([base(), refusal, []]));
        assert_eq!(rejected[2][1], base());
        let bad = json!([[1, cuts[0][2], false, [2, 0, 10]]]);
        assert_eq!(
            preview("lr_induct", json!([base(), refusal, cuts[0], [], bad])),
            json!(["counterexample", cuts[0], 1])
        );
        invalid(
            "lr_induct",
            json!([base(), events(), cuts[0], steps, [steps[1]]]),
        );
    }
}
