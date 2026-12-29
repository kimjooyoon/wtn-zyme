mod reconnect {
    use super::*;
    include!("tickets.rs");
    include!("restore.rs");
    use sha2::{Digest, Sha256};
    use wtn_zyme::recovery::Review;

    fn task(name: &str, args: Value) -> Value {
        let answer = fresh()
            .request(&json!([63, ["run", name, args], 1024]))
            .unwrap();
        assert_eq!(answer[1]["n"], 1, "{answer}");
        assert!(answer[1]["next"].is_null());
        answer[1]["data"][0].clone()
    }

    fn quote(rows: &[&str], approval: bool) -> Value {
        let hash = hex::encode(Sha256::digest(format!(
            "wtn quote v2\n3\n{}",
            rows.join("\n")
        )));
        let mut q = json!({"payer":"mina","offers":rows,"cost":9,"shortfall":0,"refused":null,
            "spend":{"free":3,"earned":6},"quote_id":hash});
        if approval {
            let binding = "b".repeat(64);
            q["approval"] = json!(binding);
            let raw = serde_json::to_vec(&("wtn-route-v1", binding, hash)).unwrap();
            q["quote_id"] = json!(hex::encode(Sha256::digest(raw)));
        }
        json!(["buy", q])
    }

    fn host() -> Value {
        json!(["a".repeat(64), "mina"])
    }
    fn lost() -> Value {
        json!(["buy", "unknown", null])
    }
    fn hold() -> Value {
        json!({"dispatch":false,"read":null,"payment":"unknown","retry":false})
    }

    #[test]
    fn quote_preserves_original_rows_and_distinct_order_without_leaking_actions() {
        let lines = [
            "# skipped z",
            "offer z mina 4 ted",
            "# skipped m",
            "offer b mina 5 ann",
        ];
        for v2 in [false, true] {
            let q = quote(&lines, v2);
            let t = task("save_review", json!([host(), q]));
            assert_eq!(t[3], 2);
            assert_eq!(task("review_bound", json!([host(), q, t])), true);
            let next = task("recover_read", json!([host(), q, t, lost()]));
            let mut proof = json!({"v":1,"quote_id":q[1]["quote_id"],"offers":lines,"free":3});
            if v2 {
                proof["v"] = 2.into();
                proof["approval"] = q[1]["approval"].clone();
            }
            let read = json!({"name":"receipts","arguments":{"ids":["z","b"],"purchase":proof}});
            let mut expected = hold();
            expected["read"] = read.clone();
            assert_eq!(next, expected);
            let actions = json!([{"name":"buy"},{"name":"commit_exact"},read,read,{"name":"give"}]);
            assert_eq!(
                task("safe_followups", json!([host(), q, t, lost(), actions])),
                expected
            );
            {
                let mut bad = read.clone();
                bad["retry_payment"] = true.into();
                assert_eq!(
                    task("safe_followups", json!([host(), q, t, lost(), [bad]])),
                    hold()
                );
            }
            let mut wrong = read.clone();
            wrong["arguments"]["ids"] = json!(["b", "z"]);
            assert_eq!(
                task("safe_followups", json!([host(), q, t, lost(), [wrong]])),
                hold()
            );
            for key in [
                "approval",
                "offers",
                "payer",
                "quote_id",
                "spend",
                "cost",
                "refused",
                "shortfall",
            ] {
                let mut bad = q.clone();
                bad[1][key] = false.into();
                assert_eq!(
                    task("recover_read", json!([host(), bad, t, lost()])),
                    hold()
                );
            }
            let mut change = q.clone();
            change[1]["spend"] = json!({"free":4,"earned":5});
            assert!(task("save_review", json!([host(), change])).is_null());
            for i in [0, 2] {
                let mut bad = q.clone();
                bad[1]["offers"].as_array_mut().unwrap().remove(i);
                assert!(task("save_review", json!([host(), bad])).is_null());
            }
            let mut other = t.clone();
            other[2] = json!("0".repeat(64));
            assert_eq!(
                task("recover_read", json!([host(), q, other, lost()])),
                hold()
            );
        }
    }

    #[test]
    fn saved_inputs_survive_restart_only_with_the_right_host() {
        let h = host();
        let q = quote(&["offer a mina 9 ted"], false);
        let t = task("save_review", json!([h, q]));
        for other in [
            json!(["c".repeat(64), "mina"]),
            json!(["a".repeat(64), "ted"]),
            json!("mina"),
            Value::Null,
        ] {
            assert_eq!(task("review_bound", json!([other, q, t])), false);
            assert_eq!(task("recover_read", json!([other, q, t, lost()])), hold());
        }
        let changed = quote(&["offer a mina 9 mill"], false);
        assert_eq!(task("recover_read", json!([h, changed, t, lost()])), hold());
        for bad in [
            quote(&["offer a mina 4 ted", "offer a mina 5 ted"], false),
            quote(&["offer a mina 9 ted\n# changed"], false),
            quote(&["offer a ted 9 ted"], true),
            quote(&["offer a mina +9 ted"], true),
            quote(&["offer a mina 9 ted x y"], false),
            quote(&["#withdrawn"], false),
        ] {
            assert!(Review::compile(&h, &bad).is_none());
        }
    }

    #[test]
    fn interrupted_maker_paths_never_select_buy_or_receipts() {
        let h = host();
        for op in ["commit_exact", "reuse_exact", "commit_group"] {
            let cost = if op == "commit_group" {
                json!([{"cost":3,"count":1},{"cost":1,"count":1}])
            } else {
                json!(4)
            };
            let q = json!([op, ["b", "a"], cost]);
            let t = task("save_review", json!([h, q]));
            for cut in ["unknown", "before_append", "after_append", "after_commit"] {
                for reply in [
                    Value::Null,
                    json!({"status":"durability_uncertain","actions":[{"name":"buy"}]}),
                    json!({"status":"revision_uncertain"}),
                    json!({"outcome":"unknown","retry":false}),
                ] {
                    let result = task("recover_read", json!([h, q, t, [op, cut, reply]]));
                    let mut expected = hold();
                    expected["read"] = json!({"name":"earnings","arguments":{"ids":["b","a"],"cost":cost,"who":"mina","summary":true,"revision":"latest"}});
                    assert_eq!(result, expected);
                }
            }
            for observation in [
                lost(),
                json!([op,"unknown",{"status":"paid"}]),
                json!([op, "unknown", {}]),
                json!([op, "retry", null]),
                json!(null),
            ] {
                assert_eq!(task("recover_read", json!([h, q, t, observation])), hold());
            }
        }
        for bad in [
            json!(["commit_exact", [], 1]),
            json!(["commit_exact", ["a", "a"], 1]),
            json!(["commit_group",["a","b"],[{"cost":1,"count":1},{"cost":2,"count":2}]]),
            json!(["commit_exact", ["a"], -1]),
            json!(["commit_exact", ["a"], 32768000000001u64]),
            json!(["commit_group", ["a", "b"], 1]),
            json!(["give", ["a"], 1]),
        ] {
            assert!(Review::compile(&h, &bad).is_none());
        }
        let ids = (0..257).map(|i| format!("n.{i}")).collect::<Vec<_>>();
        assert!(Review::compile(&h, &json!(["reuse_exact", &ids[..256], 0])).is_some());
        assert!(Review::compile(&h, &json!(["reuse_exact", &ids, 0])).is_none());
    }

    #[test]
    fn each_recovery_step_has_executable_and_bounded_discovery_edges() {
        let mut a = fresh();
        for (id, name) in [
            (750, "save_review"),
            (751, "review_bound"),
            (752, "recover_read"),
            (753, "safe_followups"),
        ] {
            let hits = all(&mut a, json!(["search", name]));
            assert_eq!(hits[0][0], id, "{hits:?}");
            let spec = all(&mut a, json!(["show", id]));
            assert!(spec[0][1].as_str().unwrap().starts_with("recovery_step."));
            assert_eq!(spec[1]["args"][1], name);
            let args = a.request(&json!([63, ["needs", name]])).unwrap();
            assert_eq!(args[1]["n"], id - 747);
            let edges = all(&mut a, json!(["edges", id]));
            for dst in ["implicit_write", "retry_uncertain_write"] {
                assert!(
                    edges.iter().any(|r| r[1] == "excludes" && r[3] == dst),
                    "{edges:?}"
                );
            }
        }
    }
}
