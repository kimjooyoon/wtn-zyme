mod fdelta {
    use super::findex::{bad, graph, linked, run};
    use super::*;
    use sha2::{Digest, Sha256};
    use std::collections::BTreeMap;

    #[test]
    fn live_delta_keys_and_exact_dependencies() {
        linked(
            "feature_delta",
            920,
            [
                ("rename_witness", None),
                ("schema_diff", None),
                ("effect_widen", Some(1)),
                ("obligation_cut", Some(2)),
                ("retired_key", Some(0)),
                ("parallel_edits", Some(3)),
                ("peer_drift", None),
                ("evidence_delta", Some(3)),
                ("delta_resume", Some(4)),
                ("inverse_update", Some(5)),
            ],
        );
    }

    #[test]
    fn relocation_preserves_only_the_same_symbol_and_origin_even_at_an_identical_path() {
        let old = json!([[8, 80, "one/sub.run"], [7, 70, "one/run"]]);
        let new = json!([[3, 30, "one/run"], [8, 80, "two/sub.run"]]);
        let delta = run("fd_rename", json!([old, new]));
        assert_eq!(
            delta,
            json!({"moves":[[8,"one/sub.run","two/sub.run"]],"added":[3],"removed":[7]})
        );
        bad("fd_rename", json!([old, [[7, 55, "one/run"]]]));
        bad(
            "fd_rename",
            json!([old, [[7, 70, "one/run"], [9, 70, "two/run"]]]),
        );
        bad(
            "fd_rename",
            json!([old, [[7, 70, "one/run"], [7, 80, "two/run"]]]),
        );
    }

    #[test]
    fn compatibility_accounts_for_presence_defaults_and_unsigned_widths() {
        let old = json!([[1, 8, true, null], [2, 16, false, 7]]);
        let allowed = json!([[3, 8, false, null], [1, 16, false, 0], [2, 16, false, 7]]);
        assert_eq!(
            run("fd_schema", json!([old, allowed])),
            json!(["additive", []])
        );
        for replacement in [
            json!([2, 8, false, 7]),
            json!([2, 16, false, 8]),
            json!([2, 16, true, null]),
        ] {
            let next = json!([[1, 8, true, null], replacement]);
            assert_eq!(
                run("fd_schema", json!([old, next])),
                json!(["breaking", [2]])
            );
        }
        assert_eq!(
            run("fd_schema", json!([old, [[3, 8, true, null]]])),
            json!(["breaking", [1, 2, 3]])
        );
        for field in [
            json!([4, 32, true, 0]),
            json!([4, 7, false, null]),
            json!([4, 8, false, 256]),
        ] {
            bad("fd_schema", json!([old, [field]]));
        }
        let max = json!([[9, 64, false, u64::MAX]]);
        assert_eq!(run("fd_schema", json!([max, max])), json!(["additive", []]));
    }

    fn registry() -> Value {
        let mut agent = fresh();
        let names: BTreeMap<_, _> = Agent::source_features()
            .unwrap()
            .into_iter()
            .filter(|(k, _)| k.starts_with("feature_index."))
            .map(|(k, _)| {
                (
                    k,
                    all(&mut agent, json!(["show", k]))[0][0].as_u64().unwrap(),
                )
            })
            .collect();
        let nodes: Vec<_> = names
            .values()
            .map(|&key| [key, key + 100, u64::from(key == 900)])
            .collect();
        let edges: Vec<_> = Agent::source_relations()
            .unwrap()
            .into_iter()
            .filter(|(_, rel, _)| *rel == "requires")
            .filter_map(|(a, _, b)| Some((*names.get(a)?, "call", *names.get(b)?)))
            .collect();
        assert_eq!((nodes.len(), edges.len()), (10, 7));
        json!([nodes, edges])
    }

    #[test]
    fn actual_registry_paths_and_dependents_change_at_the_same_pinned_node() {
        let before = registry();
        let mut after = before.clone();
        for entry in after[0].as_array_mut().unwrap() {
            if entry[0] == 900 {
                entry[2] = json!(3);
            }
        }
        let path = json!([903, 901, 900]);
        assert_eq!(
            run("fx_effect", json!([before, 903])),
            json!([1, [[1, path]]])
        );
        assert_eq!(
            run("fx_effect", json!([after, 903])),
            json!([3, [[1, path], [2, path]]])
        );
        let roots = [903, 907, 908];
        assert_eq!(
            run("fd_widen", json!([before, after, roots])),
            json!([[903, [[2, path]]], [907, [[2, [907, 900]]]]])
        );
        assert_eq!(
            run("fd_cut", json!([before, after, roots])),
            json!({"added":[],"removed":[],"affected":[900,901,903,907],"roots":[903,907]})
        );
    }

    #[test]
    fn new_indirect_authority_crosses_alias_and_invalidation_crosses_old_edges() {
        let mut after = graph();
        after[1][0][2] = json!(5);
        let roots = [1, 4, 5];
        assert_eq!(
            run("fd_widen", json!([graph(), after, roots])),
            json!([[1, [[4, [1, 2, 3, 5]]]]])
        );
        assert_eq!(
            run("fd_widen", json!([after, graph(), roots])),
            json!([[1, [[2, [1, 2, 3, 4]]]]])
        );
        let cut = run("fd_cut", json!([graph(), after, roots]));
        assert_eq!(cut["roots"], json!([1]));
        assert_eq!(cut["affected"], json!([1, 2, 3]));
        after[0].as_array_mut().unwrap().remove(3);
        after[0].as_array_mut().unwrap().push(json!([6, 16, 1]));
        assert_eq!(
            run("fd_cut", json!([graph(), after, roots])),
            json!({"added":[6],"removed":[4],"affected":[1,2,3,4,6],"roots":[1,4]})
        );
        bad("fd_cut", json!([graph(), after, [99]]));
        bad("fd_widen", json!([graph(), after, [4]]));
    }

    #[test]
    fn a_tombstone_never_binds_its_old_number_even_with_a_live_successor() {
        let links = json!([[5, 7], [3, 5], [8, null]]);
        for (key, result) in [
            (3, json!(["retired", [3, 5, 7], null])),
            (7, json!(["live", [7], 7])),
            (8, json!(["retired", [8], null])),
            (11, json!(["unknown", [], null])),
        ] {
            assert_eq!(run("fd_retired", json!([[7], links, key])), result);
        }
        bad("fd_retired", json!([[7, 5], links, 3]));
        bad("fd_retired", json!([[7], [[5, 3], [3, 5]], 7]));
        bad("fd_retired", json!([[7], [[3, 6]], 3]));
    }

    fn digest(g: &Value) -> String {
        hex::encode(Sha256::digest(serde_json::to_vec(g).unwrap()))
    }

    #[test]
    fn disjoint_edits_commute_conflicts_and_joint_dangling_edges_do_not() {
        let base = json!([[[1, 11, 0], [2, 12, 0], [3, 13, 1]], []]);
        let a = json!([[[1, [11, 0], [14, 2]]], []]);
        let b = json!([[], [[2, "call", 3, true]]]);
        let canonical = json!([[[1, 14, 2], [2, 12, 0], [3, 13, 1]], [[2, "call", 3]]]);
        let expected = json!({"commutes":true,"root":digest(&canonical)});
        assert_eq!(run("fd_parallel", json!([base, a, b])), expected);
        assert_eq!(run("fd_parallel", json!([base, b, a])), expected);
        let other = json!([[[1, [11, 0], [15, 1]]], []]);
        let drop = json!([[[3, [13, 1], null]], []]);
        for params in [
            json!([base, a, other]),
            json!([base, drop, b]),
            json!([base, b, drop]),
        ] {
            assert_eq!(
                run("fd_parallel", params),
                json!({"commutes":false,"root":null})
            );
        }
        bad("fd_parallel", json!([canonical, a, b]));
        bad(
            "fd_parallel",
            json!([base, a, [[], [[1, "call", 5, true]]]]),
        );
    }

    #[test]
    fn transitive_lock_drift_rechecks_each_client_once_in_a_diamond() {
        let old = json!([[1, 11], [2, 12], [3, 13], [4, 14], [5, 15]]);
        let new = json!([[1, 11], [2, 12], [3, 13], [4, 77], [5, 15]]);
        let edges = json!([[1, 2], [1, 3], [2, 4], [3, 4]]);
        assert_eq!(
            run("fd_peers", json!([old, new, edges])),
            json!({"changed":[4],"affected":[1,2,3,4]})
        );
        assert_eq!(
            run("fd_peers", json!([old, old, edges])),
            json!({"changed":[],"affected":[]})
        );
        bad("fd_peers", json!([old, new, [[1, 6]]]));
        bad("fd_peers", json!([old, [[1, 11], [1, 13]], []]));
    }

    #[test]
    fn changing_an_obligation_or_input_sequence_invalidates_a_proof_at_the_same_path() {
        let claims = json!([[11, 1, 50, [3]], [12, 4, 51, [1, 2]], [13, 5, 52, []]]);
        let goals = json!([[1, 50, [3]], [4, 51, [1, 2]], [5, 52, []]]);
        let check =
            |after: Value, goals: Value| run("fd_evidence", json!([graph(), after, claims, goals]));
        assert_eq!(check(graph(), goals.clone()), json!([11, 12, 13]));
        let mut edited = graph();
        edited[0][2][1] = json!(99);
        assert_eq!(check(edited, goals.clone()), json!([13]));
        let mut swapped = goals.clone();
        swapped[0][1] = json!(52);
        swapped[1][2] = json!([2, 1]);
        assert_eq!(check(graph(), swapped), json!([13]));
        bad(
            "fd_evidence",
            json!([graph(), graph(), claims, [[4, 51, [77]]]]),
        );
    }

    #[test]
    fn checkpoint_after_deletion_preserves_the_addition_and_rejects_wrong_epochs() {
        let first = run("fd_resume", json!([[4, 5], [7, 8], [3, 8], 1, null]));
        assert_eq!(first["page"], json!([["remove", 7]]));
        let token = &first["next"];
        let next = run("fd_resume", json!([[4, 5], [8, 7], [8, 3], 1, token]));
        assert_eq!(next, json!({"page":[["add",3]],"next":null}));
        bad("fd_resume", json!([[4, 6], [7, 8], [3, 8], 1, token]));
        bad("fd_resume", json!([[4, 5], [7, 8], [9, 8], 1, token]));
        bad("fd_resume", json!([[4, 5], [7, 7], [3, 8], 1, null]));
        assert_eq!(
            run("fd_resume", json!([[4, 5], [7, 8], [8, 7], 1, null]))["page"],
            json!([])
        );
    }

    #[test]
    fn inverse_matches_a_canonical_rebuild_across_all_six_edge_masks() {
        let nodes = [[1, 11, 0], [2, 12, 1], [3, 13, 0], [4, 14, 1]];
        let choices = [(1, 2), (1, 3), (1, 4), (2, 3), (2, 4), (3, 4)];
        for bits in 0..64 {
            let mut present = vec![];
            let mut edits = vec![];
            let mut undo = vec![];
            for (i, (src, dst)) in choices.into_iter().enumerate() {
                let add = (bits & (1 << i)) == 0;
                if !add {
                    present.push((src, "call", dst));
                }
                edits.push((src, "call", dst, add));
                undo.push((src, "call", dst, !add));
            }
            let hash = digest(&json!([nodes, present]));
            present.reverse();
            undo.reverse();
            let check = |reverse: Value| {
                run(
                    "fd_inverse",
                    json!([[nodes, present], [[], edits], [[], reverse]]),
                )
            };
            assert_eq!(check(json!(undo)), json!({"restored":true,"root":hash}));
            undo.pop();
            assert_eq!(check(json!(undo)), json!({"restored":false,"root":null}));
        }
        bad(
            "fd_inverse",
            json!([graph(), [[], [[1, "alias", 55, true]]], [[], []]]),
        );
    }
}
