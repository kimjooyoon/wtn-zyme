mod covplan {
    use super::*;

    fn query(a: &mut Agent, name: &str, args: &Value) -> Value {
        a.request(
            &json!([52,{"call":"task","args":["run",name,args],"tokens":4096,"remaining":65536}]),
        )
        .unwrap()[1]
            .take()
    }
    pub(super) fn invoke(name: &str, args: Value) -> Value {
        let mut agent = fresh();
        let mut result = query(&mut agent, name, &args);
        assert!(result.get("fault").is_none(), "{name} {result}");
        let mut row: Value = if result["next"].is_null() {
            assert_eq!(result["n"], 1);
            result["data"][0].take()
        } else {
            let mut buffer = String::new();
            while !result["next"].is_null() {
                let mut next = result["next"].take();
                assert_eq!(next["at"], buffer.len());
                next["tokens"] = 4096.into();
                next["remaining"] = 65536.into();
                result = agent.tool(&next);
                let part = result["part"].as_str().unwrap();
                assert!(!part.is_empty() && buffer.len() + part.len() <= 1 << 18);
                buffer.push_str(part);
            }
            serde_json::from_str(&buffer).unwrap()
        };
        assert_eq!(row["dispatch"], false);
        assert_eq!(row["authority"], "none");
        row["preview"].take()
    }
    pub(super) fn reject(name: &str, args: Value) {
        let r = query(&mut fresh(), name, &args);
        assert_eq!(r["fault"], "shape", "{name} {r}");
        assert!(r.get("data").is_none());
    }
    pub(super) fn vector(rank: u16, name: &str, args: Value, expected: Value) {
        assert_eq!(invoke(name, args.clone()), expected, "{name}");
        reject(name, json!([]));
        if std::env::var_os("ZYME_R77_VECTORS").is_some() {
            println!("R77={}", json!([rank, name, args, expected]));
        }
    }

    #[test]
    fn pinned_quote_examples() {
        vector(
            111,
            "cover_refresh",
            json!([
                [[1, 2, []], [2, 3, [1]], [3, 4, []], [4, 1, [2, 3]]],
                [[1, 5], [3, 4]]
            ]),
            json!({"invalid":[1,2,4],"fetch":[[1,5]],"deferred":[]}),
        );
        vector(
            112,
            "cover_review",
            json!([
                [1, 9, 1, 2, 3],
                [[1, 1, 5], [2, 0, 30], [3, 2, 4]],
                2,
                [2, 8, 1]
            ]),
            json!({"queries":[1,9,2,3],"missing":[9],"review_cost":8,"margins":[2,-3,-5,0]}),
        );
        vector(
            113,
            "cover_bucket",
            json!([[
                [1, "covered", 5],
                [2, "pending", 99],
                [3, "new", 4],
                [4, "held", 7]
            ]]),
            json!({"covered":[1],"pending":[2],"new":[3],"held":[4],"excluded":[],"net":9,"pending_credit":0}),
        );
        vector(
            114,
            "cover_sources",
            json!([
                [2, 8],
                [2, 3, 4],
                [
                    [1, 8, 2, 7, 1],
                    [2, 8, 2, 7, 1],
                    [3, 8, 2, 7, 1],
                    [4, 8, 3, 5, 1]
                ]
            ]),
            json!([8, [[7, 2]]]),
        );
        vector(
            115,
            "cover_routes",
            json!([
                8,
                [[10, 7], [11, 8], [12, 9], [13, 10]],
                [8, [[7, 2]]],
                [8, [[2, 8, true], [2, 10, null]], [[7, true], [9, true]]]
            ]),
            json!([
                [10, "reuse", 2],
                [11, "reprove", 2],
                [12, "make", null],
                [13, "hold", null]
            ]),
        );
        vector(
            116,
            "cover_even",
            json!([[[2, 5], [1, 7], [3, 1]], 6, 1]),
            json!({"ids":[1,2],"margin":4}),
        );
        vector(
            117,
            "cover_ceiling",
            json!([[[1, 5, 1], [2, 3, 2]], [2, 100]]),
            json!({"reuse":2,"before_spend":7,"gain":5,"max_new":4}),
        );
        vector(
            118,
            "cover_loss",
            json!([[[1, 4, 5, 1], [2, 4, 5, 1], [3, 5, 10, 1]], 2]),
            json!({"dominant":[4,5],"exposure":10,"worst":8,"ceiling":6,"gap":0}),
        );
        vector(
            119,
            "cover_assigned",
            json!([[[1, 1, 9, 1], [2, 0, 20, 1]], 6, 2]),
            json!(["assigned", [1], 2]),
        );
        vector(
            120,
            "cover_choice",
            json!([[2, -1], [0, 6], 37, 1]),
            json!(["make", 1, 2, 1]),
        );
    }

    #[test]
    fn shared_dependencies_invalidate_each_consumer_once() {
        let graph = json!([[4, 1, [2, 3]], [2, 1, [1]], [3, 1, [1]], [1, 1, []]]);
        let changed = invoke("cover_refresh", json!([graph, [[1, null]]]));
        assert_eq!(
            changed,
            json!({"invalid":[1,2,3,4],"fetch":[],"deferred":[1]})
        );
        reject("cover_refresh", json!([[[1, 1, [2]], [2, 1, [1]]], []]));
        reject("cover_refresh", json!([[[1, 1, [9]]], []]));
        reject("cover_refresh", json!([graph, [[1, 2], [1, 3]]]));
    }

    #[test]
    fn priceable_partitions_ignore_missing_pending_and_repeated_work() {
        for n in [0, 1, 1_000_000_000] {
            let rows = json!([
                [1, "held", n],
                [2, null, n],
                [3, "excluded", n],
                [4, "new", 3]
            ]);
            assert_eq!(invoke("cover_bucket", json!([rows]))["net"], 3);
            let review = invoke(
                "cover_review",
                json!([[1, 2, 1, 3], [[1, 0, n], [3, 2, 3]], 5, [2, 8, 1]]),
            );
            assert_eq!(review["margins"], json!([0, -6, -6, 0]));
            assert_eq!(review["review_cost"], 15);
        }
        reject("cover_bucket", json!([[[1, "new", 1], [1, "held", 1]]]));
        reject("cover_review", json!([[1], [[1, 3, 3]], 1, [0, 0, 0]]));
        let ids: Vec<_> = (1..=256).collect();
        let facts: Vec<_> = ids.iter().map(|i| [*i, 1, 1_000_000_000]).collect();
        let out = invoke(
            "cover_review",
            json!([ids, facts, 1_000_000_000, [0, 1, 0]]),
        );
        assert_eq!(out["margins"][0], 256_000_000_000u64);
        assert_eq!(out["review_cost"], 256_000_000_000u64);
        reject("cover_review", json!([vec![1; 257], [], 1, [0, 1, 0]]));
    }

    #[test]
    fn rechecks_need_the_source_and_revision_even_with_positive_hits() {
        let sources = json!([
            [1, 7, 3, 4, 1],
            [2, 8, 3, 5, 0],
            [3, 8, null, 6, 1],
            [4, 8, 3, null, 1],
            [5, 8, 3, 4, 1]
        ]);
        let selected = invoke("cover_sources", json!([[3, 8], [1, 2, 3, 4], sources]));
        assert_eq!(selected, json!([8, []]));
        assert_eq!(
            invoke("cover_sources", json!([[null, 8], [5], sources])),
            selected
        );
        reject(
            "cover_routes",
            json!([8, [[1, 5]], selected, [8, [[5, 5, true]], []]]),
        );
        reject("cover_routes", json!([8, [[1, 5]], selected, [7, [], []]]));
        let routes = invoke(
            "cover_routes",
            json!([
                8,
                [[1, 4], [2, 5], [3, null]],
                [8, [[4, 7], [6, 8]]],
                [8, [[8, 4, true], [7, 5, null]], [[5, null]]]
            ]),
        );
        assert_eq!(
            routes,
            json!([[1, "reuse", 7], [2, "hold", null], [3, "hold", null]])
        );
    }

    #[test]
    fn reuse_and_make_thresholds_are_strict_and_sunk_cost_is_invariant() {
        for fixed in 0i64..=14 {
            let got = invoke("cover_even", json!([[[3, 3], [2, 6], [1, 6]], fixed, 1]));
            let best = [5, 10, 12].into_iter().position(|n| n > fixed);
            if let Some(i) = best {
                assert_eq!(got["ids"], json!(&[1, 2, 3][..=i]));
            } else {
                assert_eq!(got["hold"], "unprofitable");
            }
        }
        for sunk in [0, 99, 1_000_000_000] {
            let out = invoke("cover_ceiling", json!([[[1, 5, 2]], [-8, sunk]]));
            assert_eq!(out["max_new"], 2);
            assert_eq!(out["before_spend"], -5);
        }
        assert!(invoke("cover_ceiling", json!([[[1, 0, 1]], [9, 0]]))["max_new"].is_null());
        reject("cover_even", json!([[[1, 6], [1, 6]], 1, 2]));
    }

    #[test]
    fn marginal_losses_open_orders_and_private_payers_stay_bounded() {
        let loss = invoke("cover_loss", json!([[[1, 2, 20, 15], [2, 3, 9, 1]], 6]));
        assert_eq!(loss["gap"], 1);
        assert_eq!(
            invoke("cover_loss", json!([[[1, null, 7, 0]], 2]))["hold"],
            "unknown_payer"
        );
        for n in [0, 1_000_000_000] {
            assert_eq!(
                invoke(
                    "cover_assigned",
                    json!([[[1, 1, 5, 1], [2, 0, n, 1]], 5, 0])
                ),
                json!(["pause", [], -1])
            );
        }
        for (win, margin) in [(0, 2), (37, 0), (100, -1)] {
            let got = invoke("cover_choice", json!([[2, -3], [0, -1], win, 1]));
            assert_eq!(got[1], margin);
            if win != 0 {
                assert_eq!(got[0], "wait");
            }
        }
        reject("cover_choice", json!([[1, 0], [3, 2], 101, 1]));
        reject("cover_choice", json!([[1, -1_000_000_001], [3, 2], 10, 1]));
    }
}
