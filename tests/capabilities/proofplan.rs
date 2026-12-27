mod proofplan {
    use super::gatereview::{case, invalid, preview, sha};
    use super::*;

    fn typed() -> Value {
        json!([
            [1, "amount", 4, []],
            [2, "amount", 3, []],
            [3, "add", null, [1, 2]],
            [4, "amount", 7, []],
            [5, "eq", null, [3, 4]]
        ])
    }

    fn proof() -> Value {
        let mut terms = typed();
        terms
            .as_array_mut()
            .unwrap()
            .push(json!([6, "claim", 10, [5]]));
        terms
    }

    fn grants() -> Value {
        json!([
            [1, 1, 7, 1, 15, "revoked"],
            [2, 2, 7, 1, 20, "live"],
            [3, 1, 7, 3, 12, "live"],
            [4, 1, 7, 1, 11, "live"],
            [5, 1, 7, 1, 13, "live"],
            [6, 1, 7, 1, 10, "live"]
        ])
    }

    #[test]
    fn proof_vectors_reconstruct_conclusions_and_limit_the_claim_to_its_pinned_goal() {
        case(
            201,
            "ep_goals",
            json!([1, ["revision", "balance", "scope"]]),
            json!([
                15,
                ["scope", "revision", "frame", "balance"],
                [
                    ["balance", "debit"],
                    ["revision", "increment"],
                    ["scope", "equal"]
                ]
            ]),
        );
        let origin = "a".repeat(64);
        let fact = json!([7, origin, "bool", 1]);
        case(
            202,
            "ep_axioms",
            json!([[[1, "axiom", fact, []], [2, "not", null, [1]]], 2, [fact]]),
            json!([[[7, origin]], []]),
        );
        case(
            203,
            "ep_order",
            json!([[[3, [1, 2]], [2, [1]], [1, []]], 3]),
            json!(["order", [1, 2, 3]]),
        );
        case(
            204,
            "ep_infer",
            json!([typed(), 5, []]),
            json!(["derived", "bool", 1]),
        );
        case(
            205,
            "ep_witness",
            json!([[1, 7, 0, 10], grants()]),
            json!(["candidate", 4]),
        );
        case(
            206,
            "ep_frame",
            json!([
                [1, 2, 3, 4, 5],
                [3],
                [[1, 4, 4], [2, 8, 8], [4, 0, 0], [5, 1, 1]]
            ]),
            json!([[[1, 2], [4, 5]], []]),
        );
        case(
            207,
            "ep_balance",
            json!([10, [6, 3], [4, 3], [2]]),
            json!(["balanced", [9, 7, 2, 9], 1]),
        );
        let goals = json!([[10, [], sha(proof())], [11, [10], "f".repeat(64)]]);
        case(
            208,
            "ep_queue",
            json!([goals, proof(), [[10, 6], [11, 6]]]),
            json!([11]),
        );
        case(
            209,
            "ep_lifetime",
            json!([[[1, 4, []], [2, 5, [1]], [3, 6, [1]], [4, 1, [2, 3]]]]),
            json!(["plan", 15, [[1, []], [2, []], [3, [1]], [4, [2, 3]]]]),
        );
        let mut bad = typed();
        bad[0] = json!([1, "bool", 1, []]);
        case(
            210,
            "ep_failure",
            json!([bad, 5, []]),
            json!(["sort", 3, &bad.as_array().unwrap()[..3]]),
        );
    }

    #[test]
    fn masks_cover_every_observable_and_replay_retains_its_idempotence_goal() {
        for (op, mask) in [(0, 7), (1, 15), (2, 31)] {
            let goals = preview(
                "ep_goals",
                json!([op, ["revision", "balance", "last", "scope", "receipt"]]),
            );
            assert_eq!(goals[0], mask);
            assert_eq!(goals[2].as_array().unwrap().len(), 5);
            if op == 2 {
                assert_eq!(goals[1][4], "replay");
                assert!(goals[2].as_array().unwrap().iter().all(|v| v[1] == "equal"));
            }
        }
        for bad in [
            json!([3, ["scope"]]),
            json!([0, []]),
            json!([1, ["balance", "balance"]]),
            json!([1, ["private"]]),
        ] {
            invalid("ep_goals", bad);
        }
    }

    #[test]
    fn shared_helpers_cannot_hide_transitive_or_substituted_assumptions() {
        let one = json!([7, "a".repeat(64), "bool", 1]);
        let other = json!([8, "b".repeat(64), "bool", 1]);
        let graph = json!([
            [1, "axiom", one, []],
            [2, "axiom", other, []],
            [3, "and", null, [1, 2]],
            [4, "and", null, [1, 3]]
        ]);
        assert_eq!(
            preview("ep_axioms", json!([graph, 4, [one]]))[1],
            json!([2])
        );
        assert_eq!(
            preview("ep_infer", json!([graph, 4, [one]])),
            json!(["blocked", 2, "origin"])
        );
        assert_eq!(
            preview("ep_infer", json!([graph, 4, [one, other]])),
            json!(["conditional", "bool", 1])
        );
        let mut wrong = other.clone();
        wrong[3] = json!(0);
        assert_eq!(
            preview("ep_infer", json!([graph, 4, [one, wrong]]))[2],
            "origin"
        );
        invalid("ep_axioms", json!([graph, 4, [one, one]]));
    }

    #[test]
    fn cycles_missing_terms_and_duplicate_edges_block_the_root() {
        let graph = json!([[1, [2]], [2, [1]], [3, [4]], [5, [1, 3]]]);
        assert_eq!(
            preview("ep_order", json!([graph, 5])),
            json!(["cycle", 2, 1])
        );
        assert_eq!(
            preview("ep_order", json!([graph, 3])),
            json!(["missing", 3, 4])
        );
        invalid("ep_order", json!([[[1, []], [2, [1, 1]]], 2]));
        invalid(
            "ep_order",
            json!([(1..=65).map(|i| json!([i, []])).collect::<Vec<_>>(), 2]),
        );
        assert_eq!(
            preview("ep_infer", json!([[[1, "not", null, [2]]], 1, []])),
            json!(["missing", 1, 2])
        );
    }

    #[test]
    fn independently_rechecking_the_slice_reproduces_the_first_bad_inference() {
        let mut cases = vec![];
        for (ptr, bad, why) in [
            ("/0", json!([1, "bool", 1, []]), "sort"),
            ("/0/2", json!(1_000_000_000), "range"),
            ("/2/3", json!([1]), "arity"),
        ] {
            let mut v = typed();
            *v.pointer_mut(ptr).unwrap() = bad;
            cases.push((v, why));
        }
        for (v, why) in cases {
            let slice = preview("ep_failure", json!([v, 5, []]));
            assert_eq!(slice[0], why);
            assert_eq!(slice[1], 3);
            assert!(slice[2].as_array().unwrap().len() <= 3);
            assert_eq!(
                preview("ep_infer", json!([slice[2], slice[1], []])),
                json!(["blocked", 3, why])
            );
        }
        let mut false_root = typed();
        false_root[3][2] = json!(8);
        assert_eq!(
            preview("ep_infer", json!([false_root, 5, []])),
            json!(["counterexample", "bool", 0])
        );
        assert_eq!(
            preview("ep_failure", json!([false_root, 5, []]))[0],
            "counterexample"
        );
        assert_eq!(
            preview("ep_failure", json!([typed(), 5, []])),
            json!(["none", null, []])
        );
        invalid("ep_infer", json!([[[1, "bool", 2, []]], 1, []]));
    }

    #[test]
    fn no_witness_expands_subject_scope_or_ignores_expiry_and_unknown_status() {
        let mut items = grants();
        items[3][5] = json!("unknown");
        items[4][2] = json!(8);
        assert_eq!(
            preview("ep_witness", json!([[1, 7, 0, 10], items])),
            json!(["blocked", null])
        );
        assert_eq!(
            preview("ep_witness", json!([[1, 7, 1, 10], grants()])),
            json!(["blocked", null])
        );
        items[0][3] = json!(8);
        invalid("ep_witness", json!([[1, 7, 0, 10], items]));
    }

    #[test]
    fn a_frame_hole_a_changed_fee_or_a_wrapped_total_is_never_balanced() {
        let v = preview(
            "ep_frame",
            json!([[1, 2, 3, 4, 5], [2], [[1, 0, 0], [3, 1, 1], [5, 2, 3]]]),
        );
        assert_eq!(
            v,
            json!([[[1, 1], [3, 3]], [[4, "missing"], [5, "changed"]]])
        );
        invalid("ep_frame", json!([[1], [2], []]));
        assert_eq!(
            preview("ep_balance", json!([10, [9], [7], [3]]))[0],
            "mismatch"
        );
        assert_eq!(
            preview("ep_balance", json!([10, [9, 2], [8], [3]])),
            json!(["range", [11, 8, 3, 11], null])
        );
        assert_eq!(
            preview(
                "ep_balance",
                json!([1_000_000_000, [1_000_000_000], [999_999_999], [1]])
            )[0],
            "balanced"
        );
        invalid(
            "ep_balance",
            json!([1_000_000_000, [1_000_000_001], [1], []]),
        );
    }

    #[test]
    fn duplicate_success_roots_unknowns_and_counterexamples_leave_the_right_branch_open() {
        let p = proof();
        let goals = json!([
            [10, [], sha(p.clone())],
            [11, [10], "f".repeat(64)],
            [12, [11], "a".repeat(64)]
        ]);
        let check = json!([[10, 6], [10, 6], [11, 6], [12, 99]]);
        assert_eq!(
            preview("ep_queue", json!([goals, p, check])),
            json!([11, 12])
        );
        let mut bad = p.clone();
        bad[3][2] = json!(8);
        let pin = sha(bad.clone());
        assert_eq!(
            preview("ep_queue", json!([[[10, [], pin]], bad, [[10, 6]]])),
            json!([10])
        );
        assert_eq!(
            preview("ep_queue", json!([[[10, [], pin]], p, [[10, 6]]])),
            json!([10])
        );
        invalid("ep_queue", json!([goals, p, [[13, 6]]]));
    }

    #[test]
    fn wide_shared_premises_remain_live_until_last_use_and_checker_peak_is_hard() {
        let mut dag = vec![json!([1, 20, []])];
        for i in 2..=63 {
            dag.push(json!([i, 2, [1]]));
        }
        dag.push(json!([64, 1, (2..=63).collect::<Vec<_>>()]));
        let plan = preview("ep_lifetime", json!([dag]));
        assert_eq!(plan[1], 144);
        assert_eq!(plan[2][60][1], json!([]));
        assert_eq!(plan[2][62][1], json!([1]));
        assert_eq!(plan[2][63][1].as_array().unwrap().len(), 62);
        for (size, state) in [(134_217_727, "plan"), (134_217_728, "blocked")] {
            let actual = preview("ep_lifetime", json!([[[1, size, []], [2, 1, [1]]]]));
            assert_eq!(actual[0], state);
        }
        invalid("ep_lifetime", json!([[[2, 2, [1]], [1, 1, []]]]));
    }
}
