mod findex {
    use super::*;

    pub(super) fn run(name: &str, args: Value) -> Value {
        let frame = json!([63, ["run", name, args], 4096]);
        let reply = fresh().request(&frame).unwrap();
        let row = &reply[1]["data"][0];
        assert_eq!(row["authority"], "none", "{name} {reply}");
        assert_eq!(row["dispatch"], false);
        assert!(row.get("preview").is_some());
        row["preview"].clone()
    }

    pub(super) fn bad(name: &str, args: Value) {
        let reply = fresh()
            .request(&json!([63, ["run", name, args], 1024]))
            .unwrap();
        assert_eq!(reply[1]["fault"], "shape", "{name} {reply}");
        assert!(reply[1].get("data").is_none());
    }

    pub(super) fn linked(family: &str, base: usize, leaves: [(&str, Option<usize>); 10]) {
        let mut agent = fresh();
        let links = Agent::source_relations().unwrap();
        for (i, (leaf, after)) in leaves.iter().enumerate() {
            let name = format!("{family}.{leaf}");
            let full = format!("wtn-zyme#{name}");
            let schema = all(&mut agent, json!(["show", full]));
            assert_eq!(schema[0][0], base + i);
            let op = &schema[1]["args"][1];
            assert_eq!(all(&mut agent, json!(["search", op]))[0][0], base + i);
            let q = json!({"call":"task","args":["needs",op],"remaining":1024,"tokens":768});
            let reply = agent.tool(&q);
            assert_eq!(reply["data"][0][3], "pure");
            assert!(reply["next"].is_null());
            let fields: Vec<_> = reply["data"].as_array().unwrap()[1..]
                .iter()
                .map(|p| &p[2])
                .collect();
            assert_eq!(json!(fields), schema[1]["args"][2]);
            let required: Vec<_> = links
                .iter()
                .filter(|&&(src, rel, _)| src == name && rel == "requires")
                .filter_map(|&(_, _, dst)| dst.strip_prefix(family)?.strip_prefix('.'))
                .collect();
            assert_eq!(required, after.map(|n| leaves[n].0).as_slice());
        }
    }

    #[test]
    fn live_index_keys_and_exact_dependencies() {
        linked(
            "feature_index",
            900,
            [
                ("symbol_origin", None),
                ("effect_path", Some(0)),
                ("shape_invert", None),
                ("absence_reason", Some(1)),
                ("prefix_postings", None),
                ("snapshot_cursor", Some(4)),
                ("context_slice", Some(5)),
                ("cross_owner", Some(0)),
                ("reader_epoch", Some(5)),
                ("typed_alias", Some(2)),
            ],
        );
    }

    #[test]
    fn nested_origins_keep_each_call_site_and_exclude_the_end_byte() {
        let defs = json!([
            [1, 11, 41, 0, 8, [2, 20]],
            [2, 12, 42, 17, 21, [3, 5]],
            [3, 13, 43, 5, 90, null]
        ]);
        assert_eq!(
            run("fx_origin", json!([defs, [[1, 7], [2, 17]]])),
            json!([
                [[1, 11, 41, 7], [2, 12, 42, 20], [3, 13, 43, 5]],
                [[2, 12, 42, 17], [3, 13, 43, 5]]
            ])
        );
        bad("fx_origin", json!([defs, [[1, 8]]]));
        for site in [json!([2, 21]), json!([4, 5]), json!([2]), json!([1, 3])] {
            let mut broken = defs.clone();
            broken[0][5] = site;
            bad("fx_origin", json!([broken, [[3, 6]]]));
        }
    }

    pub(super) fn graph() -> Value {
        json!([
            [[1, 11, 1], [2, 12, 0], [3, 13, 0], [4, 14, 2], [5, 15, 4]],
            [
                [3, "call", 4],
                [2, "alias", 3],
                [3, "call", 1],
                [1, "call", 2]
            ]
        ])
    }

    #[test]
    fn calls_cross_aliases_without_hiding_writes_or_repeating_a_cycle() {
        let g = graph();
        assert_eq!(
            run("fx_effect", json!([g, 1])),
            json!([3, [[1, [1]], [2, [1, 2, 3, 4]]]])
        );
        assert_eq!(run("fx_effect", json!([g, 5])), json!([4, [[4, [5]]]]));
        for edge in [
            json!([1, "call", 6]),
            json!([2, "call", 5]),
            json!([1, "call", 2]),
            json!([1, "near", 3]),
        ] {
            let mut bad_graph = graph();
            bad_graph[1].as_array_mut().unwrap().push(edge);
            bad("fx_effect", json!([bad_graph, 1]));
        }
        let mut cycle = graph();
        cycle[1] = json!([[1, "alias", 2], [2, "alias", 1]]);
        bad("fx_effect", json!([cycle, 1]));
        bad("fx_effect", json!([g, 99]));
    }

    #[test]
    fn partial_shapes_respect_borrowed_output_slot_identity() {
        let r = json!([
            [2, [1, 8], [[7, false]]],
            [1, [1, 3], [[7, true], [7, true]]],
            [3, [1], [[7, true]]]
        ]);
        assert_eq!(run("fx_shape", json!([r, [1, 0], [[0, 7]]])), json!([1, 2]));
        assert_eq!(
            run("fx_shape", json!([r, [1, 0], [[0, 0], [0, 7]]])),
            json!([2])
        );
        assert_eq!(
            run("fx_shape", json!([r, [1, 3], [[0, 7], [1, 7]]])),
            json!([1])
        );
        assert_eq!(run("fx_shape", json!([r, [1, 3], [[0, 8]]])), json!([]));
        bad("fx_shape", json!([[[1, [0], []]], [], []]));
        bad("fx_shape", json!([r, [1, 3], [[32, 7]]]));
    }

    #[test]
    fn policy_denial_requires_a_known_live_target() {
        for (key, mask, reason, missing) in [
            (6, 0, "removed", 0),
            (7, 0, "unsupported", 0),
            (8, 0, "unknown", 0),
            (1, 1, "denied", 2),
            (1, 3, "available", 0),
        ] {
            assert_eq!(
                run("fx_absence", json!([graph(), [6], [7], mask, key])),
                json!([reason, missing])
            );
        }
        bad("fx_absence", json!([graph(), [1], [], 7, 1]));
        bad("fx_absence", json!([graph(), [], [], 8, 1]));
    }

    #[test]
    fn native_registry_prefix_intervals_equal_full_scan_including_terminal() {
        let mut keys: Vec<_> = Agent::source_features()
            .unwrap()
            .into_iter()
            .filter_map(|(k, _)| k.starts_with("feature_").then_some(k))
            .collect();
        keys.extend(["feature_index", "feature_index.typed_alias.extra"]);
        keys.sort_unstable();
        keys.dedup();
        assert!(keys.len() >= 22);
        let indexed: Vec<_> = keys.iter().enumerate().map(|(i, k)| (k, i + 1)).collect();
        let prefixes = [
            "",
            "feature_index",
            "feature_index.typed_alias",
            "feature_delta.",
            "Feature",
            "zzz",
        ];
        let result = run("fx_prefix", json!([indexed, prefixes]));
        for (i, prefix) in prefixes.iter().enumerate() {
            let start = keys.iter().filter(|&&k| k < *prefix).count();
            let n = keys.iter().filter(|k| k.starts_with(prefix)).count();
            assert_eq!(result[i], json!([start, start + n]));
        }
        bad("fx_prefix", json!([[["b", 1], ["a", 2]], ["a"]]));
        bad("fx_prefix", json!([[["a", 1], ["ab", 1]], ["a"]]));
        bad("fx_prefix", json!([vec![json!(["a", 1]); 257], []]));
    }

    #[test]
    fn cursor_is_bound_to_the_snapshot_filter_and_next_rank() {
        let keys = json!([["a", 1], ["ab", 2], ["ac", 3], ["b", 4]]);
        let first = run("fx_cursor", json!([keys, 7, "a", 2, null]));
        assert_eq!(first["page"], json!([["a", 1], ["ab", 2]]));
        let mut params = json!([keys, 7, "a", 2, first["next"]]);
        assert_eq!(
            run("fx_cursor", params.clone()),
            json!({"page":[["ac",3]],"next":null})
        );
        for (slot, change) in [(1, json!(8)), (2, json!("")), (3, json!(1))] {
            let mut other = params.clone();
            other[slot] = change;
            bad("fx_cursor", other);
        }
        params[0][3][1] = json!(5);
        bad("fx_cursor", params.clone());
        params[0] = keys;
        params[4][0] = json!(1);
        bad("fx_cursor", params);
    }

    #[test]
    fn slice_counts_reserved_and_envelope_bytes_and_walks_known_edges() {
        let known = json!([[1, "call", 2]]);
        let small = json!({"edges":[[2,"alias",3]],"more":true});
        let size = |p: &Value| {
            serde_json::to_vec(&json!({"preview":p,"authority":"none","dispatch":false}))
                .unwrap()
                .len()
        };
        let exact = size(&small) + 9;
        let page = |budget| run("fx_slice", json!([graph(), 1, known, budget, 9]));
        assert_eq!(page(exact), small);
        bad("fx_slice", json!([graph(), 1, known, exact - 1, 9]));
        let full = page(4096);
        assert_eq!(
            full,
            json!({"edges":[[2,"alias",3],[3,"call",1],[3,"call",4]],"more":false})
        );
        assert_eq!(page(size(&full) + 9), full);
        assert_eq!(page(size(&full) + 8)["more"], true);
        bad("fx_slice", json!([graph(), 1, [], 4097, 0]));
        bad("fx_slice", json!([graph(), 1, [[1, "call", 4]], 400, 0]));
    }

    #[test]
    fn forked_owner_and_historical_reexports_do_not_leak_into_current_results() {
        let modules = json!([
            [1, 10, 1, "mod/x"],
            [2, 10, 2, "mod/x"],
            [3, 11, 3, "lib"],
            [4, 12, 4, "app"],
            [5, 13, 5, "lib"]
        ]);
        let pins = json!([[10, 2], [11, 3], [12, 4], [13, 6]]);
        let imports = json!([[3, 2], [4, 3], [5, 2], [4, 1]]);
        let find = |pin| run("fx_owner", json!([modules, pins, imports, ["mod/x", pin]]));
        assert_eq!(find(2), json!([10, [3, 4]]));
        assert_eq!(find(1), Value::Null);
        bad("fx_owner", json!([modules, pins, [[4, 77]], ["mod/x", 2]]));
    }

    #[test]
    fn version_roots_are_not_reclaimed_until_the_last_reader_leaves() {
        let versions = json!([[1, 71], [2, 72], [3, 73]]);
        let readers = json!([[10, 1, 71], [11, 1, 71], [12, 3, 73]]);
        for (released, drain) in [(json!([10]), json!([2])), (json!([10, 11]), json!([1, 2]))] {
            assert_eq!(
                run("fx_epoch", json!([versions, 3, readers, released]))["drain"],
                drain
            );
        }
        bad("fx_epoch", json!([versions, 3, [[10, 1, 73]], []]));
        bad("fx_epoch", json!([versions, 3, readers, [99]]));
        bad("fx_epoch", json!([versions, 2, readers, []]));
    }

    #[test]
    fn overloaded_keys_require_exact_arity_and_mask_and_a_live_target() {
        let live = json!([[3, 2, 1], [1, 1, 1], [2, 1, 2]]);
        let aliases = json!([["read", 1], ["read", 2], ["read", 3], ["read", 3]]);
        let resolved = run("fx_alias", json!([live, aliases, ["read", 1, null]]));
        assert_eq!(
            resolved,
            json!({"live":[1,2,3],"matches":[[1,1,1],[2,1,2]]})
        );
        assert_eq!(
            run("fx_alias", json!([live, aliases, ["read", 1, 2]]))["matches"],
            json!([[2, 1, 2]])
        );
        assert_eq!(
            run("fx_alias", json!([live, aliases, ["Read", 1, 2]]))["matches"],
            json!([])
        );
        bad("fx_alias", json!([live, [["read", 4]], ["read", 1, 1]]));
        bad(
            "fx_alias",
            json!([[[1, 1, 1], [2, 1, 1]], aliases, ["read", 1, 1]]),
        );
        bad(
            "fx_alias",
            json!([[[1, 1, 1], [1, 1, 1]], [], ["read", 1, 1]]),
        );
    }
}
