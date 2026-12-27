mod resume {
    use super::*;

    include!("resume/continuation.rs");

    fn graph() -> Value {
        json!([
            "test",
            4,
            [
                ["read", []],
                ["effect", [0]],
                ["read", [1]],
                ["pure", []],
                ["pure", [2, 0]]
            ]
        ])
    }

    fn answer(op: &str, args: Value) -> Value {
        let r = fresh()
            .request(&json!([63, ["run", op, args], 4096]))
            .unwrap();
        r[1].clone()
    }

    fn preview(op: &str, args: Value) -> Value {
        let v = answer(op, args);
        let p = &v["data"][0];
        assert_eq!(v["n"], 1, "{v}");
        assert_eq!(p["authority"], "none");
        assert_eq!(p["dispatch"], false);
        p["preview"].clone()
    }

    #[test]
    fn every_interruption_selects_one_read_or_holds_never_reissues_an_effect() {
        let history = json!([
            [0, "verified"],
            [1, "issued"],
            [1, "committed"],
            [1, "verified"],
            [2, "verified"],
            [4, "verified"]
        ]);
        for (i, expected) in [
            json!(["next", 0]),
            json!(["hold", 1]),
            json!(["hold", 1]),
            json!(["verify", 1]),
            json!(["next", 2]),
            json!(["next", 4]),
            json!(["done", 4]),
        ]
        .iter()
        .enumerate()
        {
            let trace = &history.as_array().unwrap()[..i];
            let result = preview("resume_cut", json!([graph(), trace]));
            assert_eq!(&result, expected);
            let bound = preview("resume_need", json!([graph(), trace, 256]));
            assert_eq!(&bound.as_array().unwrap()[..2], result.as_array().unwrap());
            if i == 5 {
                assert_eq!(bound[2], json!([2, 0]));
            }
            assert!(!bound[2].as_array().unwrap().contains(&json!(3)));
        }
    }

    #[test]
    fn refusal_is_closed_on_mixed_traces_cycles_duplicate_dependencies_and_out_of_range_edges() {
        for bad in [
            json!([[1, "issued"]]),
            json!([[0, "issued"]]),
            json!([[0, "verified"], [1, "committed"]]),
            json!([[0, "verified"], [1, "issued"], [1, "issued"]]),
            json!([[0, "verified"], [1, "verified"]]),
            json!([[0, "verified"], [1, "unknown"]]),
            json!([[0, "verified"], [1, "issued"], [2, "verified"]]),
            json!([[9, "verified"]]),
        ] {
            assert_eq!(
                answer("resume_cut", json!([graph(), bad]))["fault"],
                "shape"
            );
        }
        for bad in [json!([0, 0]), json!([1]), json!([5])] {
            let mut g = graph();
            g[2][1][1] = bad;
            assert_eq!(answer("resume_cut", json!([g, []]))["fault"], "shape");
        }
    }

    #[test]
    fn same_intent_accepts_only_permutations_of_unambiguous_named_bindings() {
        let a = "a".repeat(64);
        let b = "b".repeat(64);
        let f = |s: &str, bindings: Value| preview("resume_intent", json!([graph(), s, bindings]));
        let ab = json!([["x", a], ["y", b]]);
        let id = f(&a, ab.clone());
        assert_eq!(id, f(&a, json!([["y", b], ["x", a]])));
        assert_ne!(id, f(&b, ab));
        assert_ne!(id, f(&a, json!([["x", b], ["y", a]])));
        assert_eq!(
            answer("resume_intent", json!([graph(), a, [["x", a], ["x", a]]]))["fault"],
            "shape"
        );
    }

    #[test]
    fn live_host_policy_expiry_and_receipt_all_bind_restored_read_set() {
        let saved = json!([
            "a".repeat(64),
            "b".repeat(64),
            "c".repeat(64),
            "d".repeat(64),
            91
        ]);
        let mut live = saved.clone();
        live[4] = json!(90);
        let read = |v: &Value| {
            preview(
                "resume_reads",
                json!([
                    saved,
                    v,
                    [["read", 2], ["read", 5], ["pay", 4]],
                    [["read", 2], ["read", 3], ["read", 4], ["write", 5]]
                ]),
            )
        };
        assert_eq!(read(&live), json!(["valid", [2]]));
        for (i, why) in ["intent", "host", "policy", "artifact", "expired"]
            .into_iter()
            .enumerate()
        {
            let mut v = live.clone();
            v[i] = if i == 4 {
                json!(91)
            } else {
                json!("f".repeat(64))
            };
            assert_eq!(preview("resume_fresh", json!([saved, v])), why);
            assert_eq!(read(&v), json!([why, []]));
        }
    }

    #[test]
    fn frontier_bound_covers_the_whole_preview_and_omits_other_branches() {
        let x = json!([graph(), [], 4096]);
        let v = answer("resume_need", x);
        let n = serde_json::to_vec(&v["data"][0]).unwrap().len();
        assert!(n <= 128);
        assert_eq!(
            answer("resume_need", json!([graph(), [], n]))["data"],
            v["data"]
        );
        for cap in [0, n - 1, 4097] {
            let r = answer("resume_need", json!([graph(), [], cap]));
            assert!(r.get("data").is_none() && r.get("fault").is_some());
        }
    }
}
