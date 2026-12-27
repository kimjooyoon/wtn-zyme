mod gatereview {
    use super::*;
    use sha2::{Digest, Sha256};

    pub(super) fn sha(input: Value) -> String {
        hex::encode(Sha256::digest(serde_json::to_vec(&input).unwrap()))
    }

    pub(super) fn preview(name: &str, args: Value) -> Value {
        let r = fresh()
            .request(&json!([63, ["run", name, args], 4096]))
            .unwrap();
        let result = &r[1];
        assert_eq!(result["n"], 1, "{name} {r}");
        assert!(
            result["next"].is_null() && result["fault"].is_null(),
            "{name} {r}"
        );
        let view = &result["data"][0];
        assert_eq!(view["authority"], "none");
        assert_eq!(view["dispatch"], false);
        view["preview"].clone()
    }

    pub(super) fn invalid(name: &str, args: Value) {
        let r = fresh()
            .request(&json!([63, ["run", name, args], 4096]))
            .unwrap();
        assert_eq!(r[1]["fault"], "shape", "{name} {r}");
        assert!(r[1].get("data").is_none());
    }

    pub(super) fn case(rank: u16, name: &str, args: Value, want: Value) {
        let actual = preview(name, args.clone());
        assert_eq!(actual, want, "{rank} {name}");
        if std::env::var_os("ZYME_CAPTURE_CASES").is_some() {
            println!("\nZYME_CASE {}", json!([rank, name, args, actual]));
        }
    }

    fn dag() -> Value {
        json!([[1, []], [2, [1]], [3, [2]], [4, []]])
    }

    fn attestation() -> Value {
        json!([8, "a".repeat(40), "checks", "b".repeat(64), 7])
    }

    fn jobs() -> Value {
        let h = "c".repeat(64);
        json!([
            [1, 7, h, "mac", "arm", ["-O"], 8],
            [2, 7, h, "mac", "arm", ["-O"], 2],
            [3, 7, h, "mac", "arm", ["-g"], 1],
            [4, 7, h, "mac", "wasm", ["-O"], 1]
        ])
    }

    #[test]
    fn gate_vectors_preserve_exact_check_coverage_signs_and_release_order() {
        case(
            181,
            "gate_owners",
            json!([
                dag(),
                [1],
                [[1, 8, 10], [2, 8, 10], [3, 9, 11], [4, 12, 10]]
            ]),
            json!([[[8, 10], [9, 11]], []]),
        );
        let scope = attestation();
        case(
            182,
            "gate_scope",
            json!([scope, scope, "passed"]),
            json!(["inspect", 7]),
        );
        case(
            183,
            "gate_forecast",
            json!([
                [[8, "time", -500, 0], [8, "memory", 0, 200]],
                [[8, "time", 1000, 962], [8, "memory", 1000, 1010]]
            ]),
            json!([
                "within",
                [[8, "memory", 100, 100], [8, "time", -380, -380]],
                []
            ]),
        );
        let pairs = (1..=5).map(|n| [n, 1000, 1000 + n]).collect::<Vec<_>>();
        case(184, "gate_band", json!([pairs]), json!(["stable", 10, 50]));
        case(
            185,
            "gate_ci",
            json!([dag(), [1], [1, 2, 3, 4]]),
            json!([1, 2, 3]),
        );
        case(
            186,
            "gate_jobs",
            json!([jobs()]),
            json!([[2, [1]], [3, []], [4, []]]),
        );
        case(
            187,
            "gate_lease",
            json!([7, 10, [7, 1, 4, 10], [[7, 3, 4, 2], [7, 2, 4, 3]]]),
            json!(["candidate", [7, 2, 5, 13]]),
        );
        case(
            188,
            "gate_priority",
            json!([dag(), [[1, 1, 4], [2, 2, 3], [3, 10, 1], [4, 6, 1]]]),
            json!([[1, 10], [2, 10], [3, 10], [4, 6]]),
        );
        case(
            189,
            "gate_rollback",
            json!([dag(), [1, 2, 3, 4], [2]]),
            json!([[2, 3], [1, 4], 50]),
        );
        let genesis = sha(json!(["zyme.gate", 1, 5]));
        let prior = sha(json!([genesis, 1, 7, "passed"]));
        let next = sha(json!([prior, 2, 7, "revoked"]));
        case(
            190,
            "gate_stream",
            json!([
                5,
                [5, 1, prior],
                [[2, 7, "revoked"], [1, 7, "passed"], [2, 7, "revoked"]]
            ]),
            json!(["caught_up", [[2, 7, "revoked"]], [5, 2, next], 3]),
        );
    }

    #[test]
    fn missing_test_anchors_or_unpinned_evidence_never_cover_a_consumer() {
        assert_eq!(
            preview("gate_owners", json!([dag(), [1], [[1, 8, 1], [2, 8, 1]]])),
            json!([[[8, 1]], [3]])
        );
        invalid("gate_owners", json!([dag(), [3], [[1, 8, 1], [3, 8, 2]]]));
        let pin = attestation();
        for (i, bad) in [
            (0, json!(1)),
            (1, json!("c".repeat(40))),
            (2, json!("check")),
            (3, json!("f".repeat(64))),
            (4, json!(9)),
        ] {
            let mut run = pin.clone();
            run[i] = bad;
            assert_eq!(
                preview("gate_scope", json!([pin, run, "passed"])),
                json!(["hold", "scope"])
            );
        }
        for verdict in ["revoked", "unknown", "failed"] {
            assert_eq!(
                preview("gate_scope", json!([pin, pin, verdict])),
                json!(["hold", verdict])
            );
        }
        invalid("gate_scope", json!([pin, pin, "success"]));
    }

    #[test]
    fn memory_rises_are_independent_and_pairs_at_three_percent_remain_inconclusive() {
        let expected = json!([[8, "time", -400, 0], [9, "calls", 0, 1]]);
        let observed = json!([[8, "time", 1000, 960], [8, "memory", 3, 4]]);
        let verdict = preview("gate_forecast", json!([expected, observed]));
        assert_eq!(
            verdict,
            json!([
                "review",
                [[8, "memory", 3333, 3334], [8, "time", -400, -400]],
                [[8, "memory", "unpredicted"], [9, "calls", "missing"]]
            ])
        );
        let close = json!([[[8, "time", -3333, 0]], [[8, "time", 3, 2]]]);
        assert_eq!(
            preview("gate_forecast", close)[2],
            json!([[8, "time", "outside"]])
        );
        invalid("gate_forecast", json!([expected, [[8, "time", 0, 1]]]));
        for (n, a, b, status) in [
            (4, 1010, 1010, "inconclusive"),
            (5, 1029, 1031, "inconclusive"),
            (5, 1030, 1030, "inconclusive"),
            (5, 980, 1020, "inconclusive"),
            (128, 1031, 1034, "regression"),
        ] {
            let pairs = (1..=n)
                .map(|i| [i, 1000, if i == 1 { a } else { b }])
                .collect::<Vec<_>>();
            assert_eq!(preview("gate_band", json!([pairs]))[0], status);
        }
        invalid(
            "gate_band",
            json!([(1..=129).map(|n| [n, 1, 1]).collect::<Vec<_>>()]),
        );
    }

    #[test]
    fn every_dirty_dependency_is_selected_and_late_revocations_round_down() {
        for mask in 0..16 {
            let changes = (1..=4)
                .filter(|i| mask & (1 << (i - 1)) != 0)
                .collect::<Vec<_>>();
            let expected = (1..=4)
                .filter(|&i| changes.iter().any(|&c| c == i || (c < i && i <= 3)))
                .collect::<Vec<_>>();
            assert_eq!(
                preview("gate_ci", json!([dag(), changes, [1, 2, 3, 4]])),
                json!(expected)
            );
        }
        assert_eq!(
            preview("gate_ci", json!([dag(), [], [1, 3, 4]])),
            json!([2, 3])
        );
        invalid("gate_ci", json!([[[1, [2]], [2, [1]]], [1], []]));
        invalid("gate_priority", json!([dag(), [[1, 1, 1]]]));
        invalid("gate_rollback", json!([dag(), [3], []]));
        for n in [3, 64, 65] {
            let graph = (1..=n).map(|k| json!([k, []])).collect::<Vec<_>>();
            let args = json!([graph, (1..=n).collect::<Vec<_>>(), [2]]);
            if n == 65 {
                invalid("gate_rollback", args)
            } else {
                assert_eq!(
                    preview("gate_rollback", args)[2],
                    if n == 3 { 60 } else { 90 }
                );
            }
        }
    }

    #[test]
    fn peers_are_isolated_and_lease_races_use_the_current_epoch() {
        let mut rows = jobs();
        rows[1][3] = json!("linux");
        assert_eq!(
            preview("gate_jobs", json!([rows]))
                .as_array()
                .unwrap()
                .len(),
            4
        );
        rows[1][0] = json!(1);
        invalid("gate_jobs", json!([rows]));
        let lease = json!([7, 1, 4, 10]);
        let mut claims = json!([[7, 3, 4, 2], [7, 2, 4, 3], [7, 1, 3, 5], [9, 1, 4, 5]]);
        for _ in 0..2 {
            assert_eq!(
                preview("gate_lease", json!([7, 9, lease, claims])),
                json!(["retained", lease])
            );
            assert_eq!(
                preview("gate_lease", json!([7, 10, lease, claims])),
                json!(["candidate", [7, 2, 5, 13]])
            );
            claims.as_array_mut().unwrap().reverse();
        }
        assert_eq!(
            preview("gate_lease", json!([7, 1_000_000_000, lease, claims])),
            json!(["idle", null])
        );
        invalid("gate_lease", json!([7, 10, lease, [[7, 2, 4, 0]]]));
    }

    #[test]
    fn gate_receipt_gaps_require_the_missing_prefix_before_delivery() {
        let gap = preview(
            "gate_stream",
            json!([2, null, [[3, 1, "revoked"], [1, 1, "passed"]]]),
        );
        assert_eq!(gap[0], "gap");
        assert_eq!(gap[3], 2);
        let rows = json!([[1, 1, "passed"], [2, 1, "passed"], [3, 1, "revoked"]]);
        let next = preview("gate_stream", json!([2, gap[2], rows]));
        assert_eq!(next[1], json!([[3, 1, "revoked"]]));
        assert_eq!(
            preview("gate_stream", json!([2, next[2], rows]))[1],
            json!([])
        );
        for wrong in [
            json!([[1, 1, "failed"]]),
            json!([[1, 1, "passed"], [1, 2, "revoked"]]),
        ] {
            assert_eq!(
                preview("gate_stream", json!([2, gap[2], wrong])),
                json!(["conflict", [], gap[2], null])
            );
        }
        invalid("gate_stream", json!([3, gap[2], rows]));
    }
}
