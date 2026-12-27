mod fair {
    use super::coalesce::{case, invoke};
    use super::findex::{bad, run};
    use super::*;

    #[test]
    fn linked_tasks_and_exact_dependencies() {
        super::findex::linked(
            "writer_fairness",
            1100,
            [
                ("ticket_status", None),
                ("reader_admission", Some(0)),
                ("capacity_notification", Some(0)),
                ("key_rotation", Some(0)),
                ("deficit_carry", Some(3)),
                ("cancelled_head_removal", Some(0)),
                ("parent_task_sharing", Some(0)),
                ("priority_aging", Some(0)),
                ("lock_order_plan", Some(0)),
                ("starvation_explanation", Some(1)),
            ],
        );
    }
    fn queue() -> Value {
        json!([
            [11, 1, [1, 1]],
            [12, 1, [1, 1]],
            [21, 2, [1, 2]],
            [31, 3, [2, 1]]
        ])
    }

    #[test]
    fn fairness_examples() {
        case(
            171,
            "fair_status",
            json!([queue(), [[[1, 1], 9]]]),
            json!([[[11, 1, 9], [12, 2, 11], [21, 3, null], [31, 4, null]], 21]),
        );
        case(
            172,
            "fair_read",
            json!([255, 256, [11, 2, 3], 5]),
            json!([1, 3, "drain"]),
        );
        case(
            173,
            "fair_wake",
            json!([11, 1, [7], [["release", 7], ["register", 11]]]),
            json!([11, "grant", 2, 0]),
        );
        case(
            174,
            "fair_rotate",
            json!([queue(), [], [1, 1], 4]),
            json!([[21, 31, 11, 12], [1, 1]]),
        );
        case(
            175,
            "fair_credit",
            json!([
                [[11, [1, 1], 7], [12, [1, 1], 1], [21, [1, 2], 3]],
                [[[1, 1], 3, 2], [[1, 2], 0, 3]]
            ]),
            json!([[21], [[[1, 1], 5, 2], [[1, 2], 0, 3]], [11, 12]]),
        );
        case(176, "fair_cancel", json!([queue(), 11, 11]), json!([12, 1]));
        case(
            177,
            "fair_roots",
            json!([
                [[1, null], [2, 1], [3, 2], [4, null]],
                [[11, 1], [12, 3], [13, 2], [21, 4]],
                null,
                4
            ]),
            json!([[1, 11], [4, 21], [1, 12], [1, 13]]),
        );
        case(
            178,
            "fair_age",
            json!([[[11, 0, 1], [21, 3, 7]], 7, 6]),
            json!([11, 7, true]),
        );
        case(
            179,
            "fair_locks",
            json!([[[11, [[1, 2], [1, 1]]], [12, [[1, 1], [1, 2]]]]]),
            json!([[11, [[1, 1], [1, 2]]], [12, [[1, 1], [1, 2]]]]),
        );
        case(
            180,
            "fair_miss",
            json!([[3, 4], [1, 0, 2, 2, 1, 0, 2, 3], null]),
            json!([[3, 2, 7], [0, 4, 3, 2]]),
        );
    }

    #[test]
    fn ticket_identity_survives_shared_callers_and_cancelled_heads() {
        let mut q: Vec<_> = (1..=64).map(|i| json!([i, i % 3 + 1, [9, i]])).collect();
        let status = run("fair_status", json!([q, [[[9, 1], 77]]]));
        assert_eq!(status[1], 2);
        for i in 1..=64 {
            assert_eq!(
                status[0][i - 1],
                json!([i, i, if i == 1 { Some(77) } else { None }])
            );
        }
        q.push(json!([65, 1, [9, 65]]));
        bad("fair_status", json!([q, []]));
        bad("fair_status", json!([[q[0], q[0]], []]));
        bad("fair_status", json!([queue(), [[[1, 1], 11]]]));
        bad("fair_status", json!([queue(), [[[1, 1], 5], [[1, 1], 6]]]));
        assert_eq!(
            run("fair_cancel", json!([queue(), 21, null])),
            json!([null, 0])
        );
        bad("fair_cancel", json!([queue(), 12, null]));
        bad("fair_cancel", json!([queue(), 11, 21]));
        bad("fair_cancel", json!([queue(), 99, null]));
    }

    #[test]
    fn replenished_readers_cannot_reset_the_bypass_counter() {
        assert_eq!(
            run("fair_read", json!([0, 256, null, 300])),
            json!([256, 0, "read"])
        );
        let mut bypass = 0;
        for _ in 0..5 {
            let grant = run("fair_read", json!([255, 256, [11, bypass, 3], 20]));
            assert_eq!(grant[0], u64::from(bypass < 3));
            bypass = grant[1].as_u64().unwrap();
        }
        assert_eq!(bypass, 3);
        for active in [255, 16, 1] {
            assert_eq!(
                run("fair_read", json!([active, 256, [11, bypass, 3], 20])),
                json!([0, 3, "drain"])
            );
        }
        assert_eq!(
            run("fair_read", json!([0, 256, [11, bypass, 3], 20])),
            json!([0, 3, "writer"])
        );
        bad("fair_read", json!([257, 256, null, 1]));
        bad("fair_read", json!([1, 256, [1, 4, 3], 1]));
        bad("fair_read", json!([0, 0, null, 0]));
    }

    #[test]
    fn registration_and_release_races_leave_no_missed_wakeup_or_spare_grant() {
        let register = json!(["register", 11]);
        for at in 0..=3 {
            let mut events = vec![
                json!(["release", 1]),
                json!(["release", 3]),
                json!(["release", 2]),
            ];
            events.insert(at, register.clone());
            let kind = if at == 0 { "wake" } else { "grant" };
            assert_eq!(
                run("fair_wake", json!([11, 3, [1, 2, 3], events])),
                json!([11, kind, 2.max(at + 1), 2])
            );
        }
        assert_eq!(
            run("fair_wake", json!([11, 1, [1], [register]])),
            json!([11, "sleep", null, 0])
        );
        for events in [
            json!([register, register]),
            json!([["release", 1]]),
            json!([register, ["release", 3]]),
            json!([register, ["release", 1], ["release", 1]]),
        ] {
            bad("fair_wake", json!([11, 2, [1, 2], events]));
        }
    }

    #[test]
    fn hot_keys_and_root_fanout_cannot_take_a_sibling_turn() {
        let mut q: Vec<_> = (1..=62).map(|i| json!([i, 1, [1, 1]])).collect();
        q.extend([json!([63, 1, [1, 2]]), json!([64, 1, [1, 3]])]);
        assert_eq!(
            run("fair_rotate", json!([q, [], null, 3]))[0],
            json!([1, 63, 64])
        );
        assert_eq!(
            run("fair_rotate", json!([q, [[[1, 2], 88]], [1, 1], 3]))[0],
            json!([64, 1, 2])
        );
        bad("fair_rotate", json!([q, [], null, 65]));
        let tree = json!([[1, null], [2, 1], [3, 2], [4, null]]);
        let jobs = json!([[11, 2], [12, 3], [13, 1], [21, 4]]);
        assert_eq!(
            run("fair_roots", json!([tree, jobs, 1, 2])),
            json!([[4, 21], [1, 11]])
        );
        for invalid in [
            json!([[1, null], [2, 3], [3, 2], [4, null]]),
            json!([[1, null], [2, 1], [3, 2], [4, null], [5, 5]]),
            json!([[1, null], [2, 9], [3, 2], [4, null]]),
            json!([[1, null], [2, 1], [3, 2], [4, null], [4, 1]]),
        ] {
            bad("fair_roots", json!([invalid, jobs, null, 4]));
        }
        bad("fair_roots", json!([tree, jobs, 2, 1]));
        bad("fair_roots", json!([tree, [[1, 1], [1, 4]], null, 2]));
    }
    #[test]
    fn indivisible_costs_accumulate_credit_and_urgent_traffic_ages_out() {
        let mut credits = json!([[[1, 1], 0, 3], [[1, 2], 0, 1]]);
        for round in 1..=4 {
            let jobs = json!([[1, [1, 1], 10], [2, [1, 1], 2], [round + 2, [1, 2], 1]]);
            let result = run("fair_credit", json!([jobs, credits]));
            credits = result[1].clone();
            if round < 4 {
                assert_eq!(result[0], json!([round + 2]));
                assert_eq!(credits[0][1], round * 3);
                assert_eq!(result[2], json!([1, 2]));
            } else {
                assert_eq!(result[0], json!([1, 2, round + 2]));
                assert_eq!(result[2], json!([]));
            }
        }
        for account in [
            json!([]),
            json!([[[2, 1], 1, 3]]),
            json!([[[1, 1], 0, 0]]),
            json!([[[1, 1], 0, 1], [[1, 1], 0, 2]]),
        ] {
            bad("fair_credit", json!([[[1, [1, 1], 1]], account]));
        }
        for round in 1..=8 {
            let got = run(
                "fair_age",
                json!([[[1, 0, 0], [round + 1, 3, round]], round, 8]),
            );
            if round < 8 {
                assert_eq!(got[0], round + 1);
            } else {
                assert_eq!(got, json!([1, 8, true]));
            }
        }
        bad("fair_age", json!([[[1, 0, 9]], 8, 1]));
        bad("fair_age", json!([[[1, 4, 0]], 8, 1]));
        bad("fair_age", json!([[[1, 1, u64::MAX]], u64::MAX, 1]));
    }

    #[test]
    fn reverse_lock_orders_have_only_strictly_increasing_wait_edges() {
        let mut orders: Vec<_> = (1..=8).map(|i| [7, i]).collect();
        let mut bundles = vec![];
        for i in 1..=16 {
            orders.rotate_left(1);
            if i == 9 {
                orders.reverse();
            }
            bundles.push(json!([i, orders]));
        }
        let plan = run("fair_locks", json!([bundles]));
        for bundle in plan.as_array().unwrap() {
            for (i, k) in bundle[1].as_array().unwrap().iter().enumerate() {
                assert_eq!(*k, json!([7, i + 1]));
            }
        }
        for invalid in [
            json!([[1, []]]),
            json!([[1, [[1, 2], [1, 2]]]]),
            json!([[1, [[1, 2], [2, 1]]]]),
            json!([[1, [[1, 2]]], [1, [[1, 3]]]]),
        ] {
            bad("fair_locks", json!([invalid]));
        }
    }

    include!("fair/windows.rs");
}
