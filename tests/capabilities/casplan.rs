mod casplan {
    use super::coalesce::{case, invoke};
    use super::findex::{bad, run};
    use super::*;

    #[test]
    fn linked_tasks_and_exact_dependencies() {
        super::findex::linked(
            "revision_cas",
            1080,
            [
                ("contender_manifest", None),
                ("conditional_create", None),
                ("guarded_edit", Some(0)),
                ("refresh_decision", Some(2)),
                ("atomic_edit_bundle", Some(2)),
                ("independent_edit_split", Some(0)),
                ("intent_deduplication", Some(2)),
                ("reservation_withdrawal", Some(2)),
                ("conflict_excerpt", Some(4)),
                ("race_reproducer", Some(2)),
            ],
        );
    }

    fn state() -> Value {
        json!([[[1, 1], 7, 9], [[1, 2], 3, 8], [[1, 3], 4, 7]])
    }

    fn bundles() -> Value {
        json!([
            [11, 1, [[[1, 1], 7, 10], [[1, 2], 3, 11]]],
            [12, 2, [[[1, 3], 4, 20], [[1, 2], 3, 21]]]
        ])
    }

    #[test]
    fn overlapping_examples() {
        let image = state()[0].clone();
        let edits = json!([[11, 1, [1, 1], 7, 10], [12, 2, [1, 1], 7, 11]]);
        case(
            161,
            "cas_manifest",
            json!([edits]),
            json!([[[1, 1], 7, [[11, 1], [12, 2]]]]),
        );
        case(
            162,
            "cas_create",
            json!([[1, 1], null, [[11, 1, 9], [12, 2, 9]]]),
            json!([[[1, 1], 1, 9], [[11, true, 1], [12, false, 1]]]),
        );
        case(
            163,
            "cas_edit",
            json!([image, edits]),
            json!([[[1, 1], 8, 10], [[11, "commit", 8], [12, "stale", 8]], [11]]),
        );
        case(
            164,
            "cas_refresh",
            json!([image, [image, [[1, 1], 8, 10], [[1, 1], 9, 9]]]),
            json!([false, 9]),
        );
        case(
            165,
            "cas_bundle",
            json!([state(), bundles()]),
            json!([
                [[[1, 1], 8, 10], [[1, 2], 4, 11], [[1, 3], 4, 7]],
                [[11, true, null], [12, false, [[1, 2], 4]]]
            ]),
        );
        case(
            166,
            "cas_split",
            json!([[
                [11, [], [[1, 1]]],
                [12, [[1, 1]], [[1, 2]]],
                [13, [], [[1, 3]]]
            ]]),
            json!([[13], [[11, 12]]]),
        );
        case(
            167,
            "cas_once",
            json!([image, [edits[0], edits[0], [11, 1, [1, 1], 7, 12]]]),
            json!([
                [[1, 1], 8, 10],
                [[11, "commit", 8], [11, "commit", 8], [11, "conflict", null]],
                [11]
            ]),
        );
        case(
            168,
            "cas_withdraw",
            json!([
                image,
                [
                    ["reserve", 1, 7, [[1, 1], 7, 3]],
                    ["cancel", 1, 7],
                    ["reserve", 2, 8, [[1, 1], 7, 5]],
                    ["publish", 1, 7],
                    ["publish", 2, 8]
                ]
            ]),
            json!([
                [[1, 1], 8, 5],
                8,
                [
                    [1, "reserved"],
                    [1, "withdrawn"],
                    [2, "reserved"],
                    [1, "withdrawn"],
                    [2, "published"]
                ]
            ]),
        );
        case(
            169,
            "cas_excerpt",
            json!([state(), [[[1, 1], 6, 0], [[1, 2], 3, 0], [[1, 3], 1, 0]]]),
            json!([[[[1, 1], 6, 7], [[1, 3], 1, 4]], [[1, 1], [1, 3]]]),
        );
        case(
            170,
            "cas_replay",
            json!([
                image,
                3,
                3,
                [
                    ["compare", 2],
                    ["compare", 1],
                    ["publish", 2],
                    ["compare", 3],
                    ["publish", 3],
                    ["publish", 1]
                ],
                [1, true, 8]
            ]),
            json!([
                3,
                [1, false, 8],
                [
                    ["compare", 2],
                    ["compare", 1],
                    ["publish", 2],
                    ["publish", 1]
                ],
                [[7, 8, 3, 2], [2], [2]]
            ]),
        );
    }

    #[test]
    fn original_ids_survive_grouping_and_a_barrier_has_one_append() {
        let mut edits: Vec<_> = (1..=64)
            .map(|w| json!([100 + w, w, [1, 1], 7, 777]))
            .collect();
        edits.rotate_left(16);
        let groups = run("cas_manifest", json!([edits]));
        let ids: Vec<_> = edits.iter().map(|e| json!([e[0], e[1]])).collect();
        assert_eq!(groups, json!([[[1, 1], 7, ids]]));
        let result = run("cas_edit", json!([state()[0], edits]));
        assert_eq!(result[0], json!([[1, 1], 8, 777]));
        assert_eq!(result[2], json!([117]));
        for (i, edit) in edits.iter().enumerate() {
            assert_eq!(
                result[1][i],
                json!([edit[0], if i == 0 { "commit" } else { "stale" }, 8])
            );
        }
        edits.push(json!([165, 65, [1, 1], 7, 777]));
        bad("cas_manifest", json!([edits]));
        bad("cas_manifest", json!([[edits[0], edits[0]]]));
        let mut mixed = edits[0..3].to_vec();
        mixed[1][2][0] = json!(2);
        mixed[2][3] = json!(8);
        assert_eq!(
            run("cas_manifest", json!([mixed]))
                .as_array()
                .unwrap()
                .len(),
            3
        );
        bad("cas_edit", json!([state()[0], mixed]));
    }

    #[test]
    fn existing_owner_and_aba_are_fenced_even_with_the_same_payload() {
        let offers = json!([[7, 71, 5], [8, 72, 5]]);
        let stored = run("cas_create", json!([[1, 2], null, offers]))[0].take();
        assert_eq!(
            run("cas_create", json!([[1, 2], stored, offers]))[1],
            json!([[7, false, 71], [8, false, 71]])
        );
        bad("cas_create", json!([[2, 2], stored, offers]));
        bad("cas_create", json!([[1, 2], null, [offers[0], offers[0]]]));
        let a = state()[0].clone();
        let b = json!([[1, 1], 8, 4]);
        let c = json!([[1, 1], 9, 9]);
        assert_eq!(run("cas_refresh", json!([c, [a, b, c]])), json!([true, 9]));
        for bad_history in [
            json!([a, c]),
            json!([a, a]),
            json!([b, a]),
            json!([[[1, 1], 7, 0]]),
            json!([[[2, 1], 7, 9]]),
        ] {
            bad("cas_refresh", json!([a, bad_history]));
        }
        assert_eq!(
            run(
                "cas_edit",
                json!([c, [[1, 3, [1, 1], 7, 6], [2, 4, [1, 1], 9, 6]]])
            )[2],
            json!([2])
        );
        bad(
            "cas_edit",
            json!([[[1, 1], u64::MAX, 0], [[1, 1, [1, 1], u64::MAX, 1]]]),
        );
    }

    #[test]
    fn neither_order_of_overlapping_bundles_leaks_private_edits() {
        let b = bundles();
        for (first, loser, untouched) in [(0, 1, 2), (1, 0, 0)] {
            let result = run("cas_bundle", json!([state(), [b[first], b[loser]]]));
            assert_eq!(result[1][0][1], true);
            assert_eq!(result[1][1][1], false);
            assert_eq!(result[0][untouched], state()[untouched]);
            assert_eq!(result[0][1][2], b[first][2][1][2]);
            assert_eq!(
                run("cas_excerpt", json!([result[0], b[loser][2]]))[1],
                json!([[1, 2]])
            );
        }
        bad("cas_bundle", json!([state(), [b[0], b[0]]]));
        bad(
            "cas_bundle",
            json!([state(), [[1, 8, [state()[0], state()[0]]]]]),
        );
        bad(
            "cas_bundle",
            json!([
                [state()[0], [[2, 2], 3, 6]],
                [[1, 8, [state()[0], [[2, 2], 3, 6]]]]
            ]),
        );
        bad("cas_excerpt", json!([state(), b[0][2]]));
        bad("cas_excerpt", json!([state(), [[[2, 1], 6, 5]]]));
    }
    #[test]
    fn hidden_read_edges_form_transitive_conflict_groups() {
        let sets = json!([
            [2, [[1, 4]], [[1, 2]]],
            [3, [], [[1, 4]]],
            [4, [[1, 2]], [[1, 5]]],
            [5, [], [[2, 4]]],
            [6, [[1, 9]], [[1, 13]]],
            [7, [[1, 9]], [[1, 14]]]
        ]);
        assert_eq!(
            run("cas_split", json!([sets])),
            json!([[5, 6, 7], [[2, 3, 4]]])
        );
        for set in [
            json!([1, [], []]),
            json!([1, [[1, 2]], [[2, 3]]]),
            json!([1, [], [[1, 1], [1, 1]]]),
            json!([1, [], [[0, 1]]]),
        ] {
            bad("cas_split", json!([[set]]));
        }
    }

    include!("casplan/race.rs");
}
