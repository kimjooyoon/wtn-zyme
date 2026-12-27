mod dindex {
    use super::*;

    const HOST: [u64; 4] = [1, 2, 3, 7];

    fn run(name: &str, args: Value) -> Value {
        let r = fresh()
            .request(&json!([63, ["run", name, args], 4096]))
            .unwrap();
        let view = &r[1]["data"][0];
        assert_eq!(view["authority"], "none", "{name} {r}");
        assert_eq!(view["dispatch"], false);
        view["preview"].clone()
    }

    fn bad(name: &str, args: Value) {
        let r = fresh()
            .request(&json!([63, ["run", name, args], 4096]))
            .unwrap();
        assert_eq!(r[1]["fault"], "shape", "{name} {r}");
        assert!(r[1].get("data").is_none());
    }

    #[test]
    fn exact_twenty_byte_sample_keeps_binary_and_text_distinct() {
        let orders = json!([
            ["a", 1, "ff", false],
            ["b", 2, "ff", true],
            ["c", 3, "6666", true],
            ["d", 4, "ff", true]
        ]);
        let mode = json!(["hex", true]);
        let slots = run("page_slots", json!([HOST, orders]));
        assert_eq!(slots, json!([7, 3, [null, 0, 1, 2]]));
        assert_eq!(
            run("page_mask", json!([HOST, orders])),
            json!([null, "b", "c", "d"])
        );
        assert_eq!(
            run("page_anchors", json!([HOST, orders, false])),
            json!([null, 1, 2, 3])
        );
        assert_eq!(
            run("page_anchors", json!([HOST, orders, true])),
            json!([null, 1, 2, 1])
        );
        let costs = run("page_costs", json!([HOST, orders, mode]));
        assert_eq!(costs, json!([[4, 4, 6, 1], 20]));
        assert_eq!(
            run("page_mode", json!([HOST, orders, "hex"])),
            json!([true, 20, 3])
        );
        let out = run("page_prefix", json!([HOST, orders, mode, null, 20]));
        assert_eq!(
            out,
            json!({"items":[null,"ff","6666",1],"bytes":20,"count":4,"next_index":null})
        );
        let wire = run(
            "page_prefix",
            json!([HOST, orders, ["original", true], null, 64]),
        );
        assert_eq!(wire["items"], json!([null,{"hex":"ff"},"ff",1]));
    }

    #[test]
    fn pin_rejects_conflicting_tokens_and_oversized_or_untyped_orders() {
        let a = json!(["a", u64::MAX, "ff", true]);
        for other in [
            json!(["b", u64::MAX, "00", false]),
            json!(["a", 9, "ff", true]),
            json!(["a", u64::MAX, "ff", false]),
            json!(["b", 1, "0", false]),
            json!(["x", 1, "FF", true]),
            json!(["x", 1, "ff", 1]),
            json!(["x", 1, "ff".repeat(4097), true]),
            json!(["x", 1, "ff", true, 0]),
        ] {
            bad("page_slots", json!([HOST, [a, other]]));
        }
        bad("page_slots", json!([[1, 2, 0, 7], [a]]));
        bad("page_slots", json!([HOST, []]));
        bad("page_slots", json!([HOST, vec![a.clone(); 257]]));
        let slots = run("page_slots", json!([HOST, vec![a; 256]]));
        assert_eq!(slots[2], json!(vec![0; 256]));
    }

    #[test]
    fn every_hidden_alias_permutation_preserves_the_first_visible_literal() {
        let data = [
            ("hidden1", 77, false),
            ("a", 77, true),
            ("hidden2", 77, false),
            ("b", 77, true),
        ];
        let mut permutations = 0;
        for code in 0usize..256 {
            let indices = [0, 2, 4, 6].map(|shift| (code >> shift) & 3usize);
            if indices
                .iter()
                .copied()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                != 4
            {
                continue;
            }
            let rows = indices.map(|i| {
                let (name, at, show) = data[i];
                json!([name, at, "ffaa", show])
            });
            let first = indices.iter().position(|&i| data[i].2).unwrap();
            let slots = indices.map(|i| data[i].2.then_some(0));
            let positions = indices.map(|i| data[i].2.then_some(first));
            assert_eq!(run("page_slots", json!([HOST, rows])), json!([7, 1, slots]));
            for same in [false, true] {
                let anchors = run("page_anchors", json!([HOST, rows, same]));
                assert_eq!(anchors, json!(positions));
                let mode = json!(["original", same]);
                let out = run("page_prefix", json!([HOST, rows, mode, null, 256]));
                let q = json!([HOST, rows, mode, null, out["items"]]);
                let expanded = run("page_expand", q);
                assert_eq!(
                    expanded,
                    json!(indices.map(|i| data[i].2.then_some("ffaa")))
                );
            }
            permutations += 1;
        }
        assert_eq!(permutations, 24);
    }

    #[test]
    fn escaped_costs_include_zero_based_three_digit_references() {
        let text = "\0\t\n\"\\한";
        let mut rows = vec![json!(["hidden", 0, "aa", false]); 100];
        rows.extend([
            json!(["a", 1, hex::encode(text), true]),
            json!(["b", 1, hex::encode(text), true]),
            json!(["c", 2, "ff", true]),
        ]);
        let got = run("page_costs", json!([HOST, rows, ["original", false]]));
        let mut wire = vec![Value::Null; 100];
        wire.extend([json!(text), json!(100), json!({"hex":"ff"})]);
        let sizes: Vec<_> = wire.iter().map(|v| v.to_string().len()).collect();
        assert_eq!(got, json!([sizes, json!(wire).to_string().len()]));
        assert_eq!(got[0][101], 3);
        let exact = run("page_mode", json!([HOST, rows, "original"]));
        assert_eq!(exact, json!([false, got[1], 0]));
    }

    #[test]
    fn every_budget_selects_a_maximal_well_formed_prefix_or_holds() {
        let text = "\"\\\0한";
        let a = json!(["a", 11, hex::encode(text), true]);
        let b = json!(["b", 12, "ff", true]);
        let rows = json!([
            a,
            b,
            ["hidden", 11, hex::encode(text), false],
            a,
            ["c", 13, "6666", true],
            b
        ]);
        let items = [
            json!(text),
            json!({"hex":"ff"}),
            Value::Null,
            json!(0),
            json!("ff"),
            json!(1),
        ];
        let costs: Vec<_> = (1..=items.len())
            .map(|n| json!(&items[..n]).to_string().len())
            .collect();
        for budget in 1..=costs[items.len() - 1] + 1 {
            let expected = costs.iter().take_while(|&&n| n <= budget).count();
            let q = json!([HOST, rows, ["original", false], null, budget]);
            let page = run("page_prefix", q);
            if expected == 0 {
                assert_eq!(page, json!({"hold":"oversize_head","required":costs[0]}));
            } else {
                assert_eq!(page["count"], expected);
                assert_eq!(page["items"], json!(&items[..expected]));
                assert_eq!(page["bytes"], costs[expected - 1]);
                assert_eq!(
                    page["next_index"],
                    json!((expected < items.len()).then_some(expected))
                );
            }
        }
    }

    #[test]
    fn fallback_respects_pins_projection_fields_and_visibility() {
        let pick = |show: bool, cap: usize, mask: usize| {
            let choices = json!([["read", 1, 8], ["project", 3, 9], ["project", 7, 13]]);
            run("page_fallback", json!([show, 12, cap, mask, choices]))
        };
        assert_eq!(pick(true, 14, 7), json!(["page", 14]));
        assert_eq!(pick(true, 13, 1), json!(["read", 8]));
        assert_eq!(pick(true, 13, 3), json!(["project", 9]));
        assert_eq!(pick(true, 13, 5), json!(["project", 13]));
        assert_eq!(pick(true, 12, 7), json!({"hold":"oversize_head"}));
        assert_eq!(pick(false, 13, 1), json!({"hold":"withheld"}));
        bad("page_fallback", json!([true, 12, 11, 3, [["read", 3, 4]]]));
    }

    fn suffix() -> (Value, Value, Value) {
        let a = json!(["a", 5, "aa", true]);
        let rows = json!([
            a,
            a,
            ["b", 6, "bb", true],
            ["c", 7, "cc", true],
            ["d", 5, "aa", false],
            a,
            ["e", 8, "ee", true],
            ["f", 9, "ff", true]
        ]);
        let mode = json!(["hex", false]);
        let first = run("page_prefix", json!([HOST, rows, mode, null, 6]));
        assert_eq!(first["items"], json!(["aa"]));
        let cursor = run(
            "page_suffix",
            json!([HOST, rows, mode, null, 6, first["count"]]),
        );
        assert_eq!(cursor[0], 1);
        (rows, mode, cursor)
    }

    #[test]
    fn suffix_is_bound_to_all_ordered_ids_host_mode_and_cut() {
        let (rows, mode, cursor) = suffix();
        let q = json!([HOST, rows, mode, cursor, 80]);
        let next = run("page_prefix", q.clone());
        assert_eq!(
            next["items"],
            json!(["aa", "bb", "cc", null, 0, "ee", "ff"])
        );
        assert!(run("page_suffix", json!([HOST, rows, mode, cursor, 80, 7])).is_null());
        for (i, j, v) in [
            (0, 1, json!(3)),
            (0, 2, json!(4)),
            (0, 3, json!(8)),
            (2, 1, json!(true)),
            (3, 0, json!(2)),
        ] {
            let mut wrong = q.clone();
            wrong[i][j] = v;
            bad("page_prefix", wrong);
        }
        let mut reordered = q;
        reordered[1].as_array_mut().unwrap().swap(6, 7);
        bad("page_prefix", reordered);
        bad("page_suffix", json!([HOST, rows, mode, null, 6, 2]));
        bad("page_suffix", json!([HOST, rows, mode, null, 5, 0]));
    }

    #[test]
    fn cached_holes_skip_only_verified_suffix_sources() {
        let (rows, mode, cursor) = suffix();
        let cache = json!([[2, HOST, "b", 6, "bb"]]);
        let found = run("page_ranges", json!([HOST, rows, mode, cursor, cache]));
        assert_eq!(found["ranges"], json!([[1, 2], [3, 4], [6, 8]]));
        assert_eq!(
            found["slots"],
            json!([
                ["read", 0, 0],
                ["cache", 1],
                ["read", 1, 0],
                null,
                ["read", 0, 0],
                ["read", 2, 0],
                ["read", 2, 1]
            ])
        );
        for entry in [
            json!([0, HOST, "a", 5, "aa"]),
            json!([4, HOST, "d", 5, "aa"]),
            json!([2, [1, 2, 3, 8], "b", 6, "bb"]),
            json!([2, HOST, "b", 6, "ff"]),
        ] {
            bad("page_ranges", json!([HOST, rows, mode, cursor, [entry]]));
        }
    }

    #[test]
    fn wire_references_must_target_a_visible_local_literal_directly() {
        let rows = json!([
            ["x", 7, "ff", false],
            ["a", 7, "ff", true],
            ["b", 7, "ff", true],
            ["c", 7, "ff", true]
        ]);
        let mode = json!(["original", false]);
        let lit = json!({"hex":"ff"});
        for wire in [
            json!([null, 2, lit, 1]),
            json!([0, lit, 1, 1]),
            json!([null, lit, 0, 1]),
            json!([null, lit, 1, 2]),
            json!([null, "ff", 1, 1]),
            json!([null, lit, lit, 1]),
        ] {
            bad("page_expand", json!([HOST, rows, mode, null, wire]));
        }
        let mut agent = fresh();
        let prefix = json!(["run", "page_prefix", [HOST, rows, mode, null, 128]]);
        let reply = agent.request(&json!([63, prefix, 2048])).unwrap();
        let path = json!([reply[1]["ref"], 0, "preview", "items"]);
        let args = json!([HOST,rows,mode,null,{"2":path}]);
        let scoped = json!(["scoped", "page_expand", args, [[4, path]]]);
        let got = agent.request(&json!([63, scoped, 2048])).unwrap();
        assert_eq!(
            got[1]["data"][0]["preview"],
            json!([null, "ff", "ff", "ff"])
        );
    }

    #[test]
    fn cache_alias_reuse_is_local_to_the_selected_visibility_and_mode() {
        let rows = json!([
            ["a", 5, "ff", true],
            ["b", 7, "ff", true],
            ["secret", 7, "ff", false]
        ]);
        let cache = json!([[1, HOST, "b", 7, "ff"]]);
        let ranges = |same| {
            run(
                "page_ranges",
                json!([HOST, rows, ["hex", same], null, cache]),
            )
        };
        assert_eq!(ranges(false)["ranges"], json!([[0, 1]]));
        let merged = ranges(true);
        assert_eq!(
            merged,
            json!({"ranges":[],"slots":[["cache",1],["cache",1],null]})
        );
        let invisible = json!([["private", 8, "ffee", false]]);
        let anon = json!([1, 2, 0, 7]);
        let page = run(
            "page_prefix",
            json!([anon, invisible, ["original", true], null, 6]),
        );
        assert_eq!(page["items"], json!([null]));
        let display = json!(["ff", "ff", null]);
        bad(
            "page_expand",
            json!([HOST, rows, ["original", true], null, display]),
        );
    }

    #[test]
    fn full_binary_body_and_escaped_control_size_never_use_display_costs() {
        let mode = json!(["original", false]);
        for (raw, literal) in [
            ("ff".repeat(4096), json!({"hex":"ff".repeat(4096)})),
            ("00".repeat(4096), json!("\0".repeat(4096))),
        ] {
            let rows = json!([["x", 4, raw, true]]);
            let bytes = literal.to_string().len();
            let q = json!([HOST, rows, mode]);
            assert_eq!(run("page_costs", q), json!([[bytes], bytes + 2]));
            let page = run("page_prefix", json!([HOST, rows, mode, null, bytes + 1]));
            assert_eq!(page, json!({"hold":"oversize_head","required":bytes+2}));
        }
    }
}
