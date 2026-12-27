mod usage {
    use super::*;

    const A: [u64; 4] = [10, 71, 3, 5];
    const B: [u64; 4] = [20, 71, 3, 5];
    const C: [u64; 4] = [30, 73, 4, 5];

    fn run(agent: &mut Agent, op: &str, args: Value) -> Value {
        let out = agent
            .request(&json!([63, ["run", op, args], 4096]))
            .unwrap();
        let row = &out[1]["data"][0];
        assert_eq!(row["authority"], "none", "{op} {out}");
        assert_eq!(row["dispatch"], false);
        row["preview"].clone()
    }

    fn invalid(agent: &mut Agent, op: &str, args: Value) {
        let out = agent
            .request(&json!([63, ["run", op, args], 1024]))
            .unwrap();
        assert_eq!(out[1]["fault"], "shape", "{op} {out}");
        assert!(out[1].get("data").is_none());
    }

    #[test]
    fn ranked_tasks_are_discoverable_with_exact_dependencies() {
        let mut agent = fresh();
        let relations = Agent::source_relations().unwrap();
        let names = [
            ("payment_fact_projection", None),
            ("host_event_normalization", None),
            ("order_content_join", Some(1)),
            ("consumption_event_dedup", Some(2)),
            ("dependent_use_invalidation", Some(3)),
            ("missing_use_query", Some(0)),
            ("consumer_work_routing", Some(4)),
            ("partial_batch_resume", Some(6)),
            ("receipt_capability_firewall", Some(0)),
            ("downstream_use_isolation", Some(8)),
        ];
        for (i, (leaf, after)) in names.iter().enumerate() {
            let key = format!("consumption_check.{leaf}");
            let show = all(&mut agent, json!(["show", format!("wtn-zyme#{key}")]));
            assert_eq!(show[0][0], 840 + i);
            assert_eq!(show[1]["authority"], "none");
            assert_eq!(show[1]["dispatch"], false);
            let op = &show[1]["args"][1];
            assert_eq!(all(&mut agent, json!(["search", op]))[0][0], 840 + i);
            let query = json!({"call":"task","args":["needs",op],"remaining":1024,"tokens":768});
            let needs = agent.tool(&query);
            assert_eq!(needs["data"][0][3], "pure", "{needs}");
            assert!(needs["next"].is_null());
            let ports = &needs["data"].as_array().unwrap()[1..];
            let labels: Vec<_> = ports.iter().map(|p| &p[2]).collect();
            assert_eq!(json!(labels), show[1]["args"][2]);
            let required: Vec<_> = relations
                .iter()
                .filter_map(|&(src, rel, dst)| {
                    (src == key && rel == "requires")
                        .then(|| dst.strip_prefix("consumption_check."))
                        .flatten()
                })
                .collect();
            assert_eq!(required, after.map(|j: usize| names[j].0).as_slice());
        }
    }

    #[test]
    fn payment_only_projects_the_verified_original_order() {
        let mut a = fresh();
        let receipts = json!([["paid", B], ["unknown", C], ["paid", A]]);
        let fact = run(&mut a, "use_payment", json!([10, receipts]));
        assert_eq!(fact, json!({"paid":A,"use":"unknown","grant":false}));
        for order in [1, 30] {
            assert_eq!(
                run(&mut a, "use_payment", json!([order, receipts])),
                Value::Null
            );
        }
        assert_eq!(
            run(&mut a, "use_payment", json!([10, [["not_paid", A]]])),
            Value::Null
        );
        invalid(
            &mut a,
            "use_payment",
            json!([10, [["paid", A], ["unknown", A]]]),
        );
        invalid(
            &mut a,
            "use_payment",
            json!([10, [["paid", A], ["used", B]]]),
        );
        assert_eq!(
            run(&mut a, "use_match", json!([fact["paid"], null])),
            json!([false, false])
        );
    }

    #[test]
    fn only_host_use_of_the_exact_revision_order_octets_and_consumer_matches() {
        let mut a = fresh();
        let host = json!([
            [1, "read", A],
            [2, "proof", A],
            [3, "preview", A],
            [4, "report", B],
            [5, "use", A],
            [5, "use", A]
        ]);
        let events = run(
            &mut a,
            "use_host",
            json!([host, [[1, "use", B], [6, "use", C]]]),
        );
        assert_eq!(events, json!([[5, A]]));
        assert_eq!(
            run(&mut a, "use_match", json!([A, events[0][1]])),
            json!([true, false])
        );
        for i in 0..4 {
            let mut foreign = A;
            foreign[i] += 1;
            assert_eq!(
                run(&mut a, "use_match", json!([A, foreign])),
                json!([false, false])
            );
        }
        invalid(
            &mut a,
            "use_host",
            json!([[[3, "read", A], [3, "use", A]], []]),
        );
        invalid(&mut a, "use_host", json!([[], [[3, "consume", A]]]));
        invalid(&mut a, "use_match", json!([A, [10, "71", 3, 5]]));
    }

    #[test]
    fn replay_is_idempotent_and_conflicting_ids_fail_across_reopen() {
        let saved = run(
            &mut fresh(),
            "use_dedup",
            json!([[], [[2, B], [1, A], [2, B]]]),
        );
        assert_eq!(saved, json!([[1, A], [2, B]]));
        let mut a = fresh();
        assert_eq!(run(&mut a, "use_dedup", json!([saved, saved])), saved);
        invalid(&mut a, "use_dedup", json!([saved, [[1, B]]]));
        invalid(&mut a, "use_dedup", json!([[], [[1, A], [1, C]]]));
    }

    #[test]
    fn a_changed_shared_input_invalidates_only_its_descendants_even_after_restart() {
        let mut a = fresh();
        let d = [40, 74, 4, 5];
        let e = [50, 75, 5, 5];
        let edges = json!([[1, 3], [2, 3], [0, 1], [0, 2]]);
        let all = json!([[1, A], [2, B], [3, C], [4, d], [5, e]]);
        let before = run(
            &mut a,
            "use_resume",
            json!([[A, B, C, d, e], all, null, edges]),
        );
        let replacement = [10, 99, 3, 6];
        let mut args = json!([[replacement, B, C, d, e], all, before["checkpoint"], edges]);
        assert_eq!(
            run(&mut a, "use_invalidate", args.clone()),
            json!({"affected":[0,1,2,3],"needs_use":[0,1,2,3],"reused":[4]})
        );
        let partial = run(&mut a, "use_resume", args.clone());
        assert_eq!(partial["pending"], json!([0, 1, 2, 3]));
        args[2] = partial["checkpoint"].clone();
        assert_eq!(run(&mut fresh(), "use_resume", args.clone()), partial);
        args[1] = json!([[6, replacement], [7, B]]);
        assert_eq!(
            run(&mut a, "use_route", args.clone()),
            json!([[3, [0, 1], []], [4, [], [2, 3]], [5, [4], []]])
        );
        args[1] = json!([[1, replacement]]);
        invalid(&mut a, "use_resume", args);
    }

    #[test]
    fn missing_queries_and_worker_routes_keep_distinct_consumers_and_sparse_positions() {
        let mut a = fresh();
        let other = [10, 71, 4, 5];
        let mut args = json!([[A, B, C], [[9, B]], null, []]);
        let mid = run(&mut a, "use_resume", args.clone());
        assert_eq!(mid["cursor"], 0);
        assert_eq!(mid["pending"], json!([0, 2]));
        args[2] = mid["checkpoint"].clone();
        args[1] = json!([[10, A]]);
        let next = run(&mut a, "use_resume", args.clone());
        assert_eq!(next["cursor"], 2);
        assert_eq!(next["pending"], json!([2]));
        let end = run(
            &mut a,
            "use_resume",
            json!([[A, B, C], [[11, C]], next["checkpoint"], []]),
        );
        assert_eq!(end["cursor"], Value::Null);
        assert_eq!(end["pending"], json!([]));
        let mut work = json!([[A, other, other, B], [[4, A], [5, B]], null, []]);
        assert_eq!(run(&mut a, "use_missing", work.clone()), json!([other]));
        assert_eq!(
            run(&mut a, "use_route", work.clone()),
            json!([[3, [0, 3], []], [4, [], [1, 2]]])
        );
        work[1] = json!([[4, A], [5, B], [6, other]]);
        assert_eq!(run(&mut a, "use_missing", work), json!([]));
    }

    #[test]
    fn paid_receipts_cannot_extend_revoked_expired_or_foreign_read_grants() {
        let mut a = fresh();
        let host = [41, 51, 3, 8];
        let grants = json!([
            [41, 51, 3, 10, 8, false],
            [41, 51, 3, 20, 9, true],
            [41, 51, 3, 30, 9, false],
            [41, 52, 3, 10, 9, false],
            [42, 51, 3, 10, 9, false],
            [41, 51, 4, 10, 9, false]
        ]);
        for paid in [A, B, C] {
            let view = run(&mut a, "use_firewall", json!([paid, host, grants]));
            assert_eq!(
                view,
                json!({"host":host,"read":[30],"paid_visible":paid==C,"grant":false})
            );
        }
        invalid(
            &mut a,
            "use_firewall",
            json!([
                A,
                host,
                [[41, 51, 3, 10, 9, true], [41, 51, 3, 10, 9, false]]
            ]),
        );
    }

    #[test]
    fn exported_summary_carries_no_input_capability_or_consumption_for_the_recipient() {
        let mut a = fresh();
        let mut args = json!([
            [A, A, B, C],
            [[1, A], [2, A], [3, B], [4, C]],
            null,
            [],
            [41, 51, 7, 8],
            [],
            [10, 30]
        ]);
        assert_eq!(
            run(&mut a, "use_export", args.clone()),
            json!({"to":7,"confirmed":2,"own":0,"visible":[],"added":[]})
        );
        args[4][2] = json!(3);
        args[5] = json!([[41, 51, 3, 10, 9, false], [41, 51, 3, 20, 9, false]]);
        assert_eq!(
            run(&mut a, "use_export", args.clone()),
            json!({"to":3,"confirmed":2,"own":1,"visible":[10],"added":[]})
        );
        args[6] = json!([40]);
        invalid(&mut a, "use_export", args);
    }

    #[test]
    fn malformed_bindings_edges_and_checkpoint_witnesses_fail_closed() {
        let mut a = fresh();
        for args in [
            json!([[], [], null, []]),
            json!([[A], [[0, A]], null, []]),
            json!([[[10, 71, 0, 5]], [], null, []]),
            json!([[[10, 71, 3, 1000000001]], [], null, []]),
            json!([[A, B], [], null, [[0, 1], [1, 0]]]),
            json!([[A], [], null, [[1, 0]]]),
            json!([[A], [], [[A], [[1, B]], [1], []], []]),
            json!([[A], [], [[A], [], [1], []], []]),
            json!([[A], [], [[A, B], [], [null], []], []]),
            json!([vec![A; 257], [], null, []]),
        ] {
            invalid(&mut a, "use_resume", args);
        }
    }

    #[test]
    fn wtn_receipt_rows_and_local_events_agree_with_independent_masks_at_each_cut() {
        use sha2::{Digest, Sha256};
        use wtn_zyme::recovery::Review;

        let host = json!(["c".repeat(64), "buyer"]);
        let offers = [A, B, C].map(|b| format!("offer {} buyer 20 maker", b[0]));
        let quote = hex::encode(Sha256::digest(format!(
            "wtn quote v2\n0\n{}",
            offers.join("\n")
        )));
        let input = json!(["buy",{"payer":"buyer","offers":offers,"cost":60,"quote_id":quote,
            "refused":null,"shortfall":0,"spend":{"free":0,"earned":60}}]);
        let page = json!({"revision":"d".repeat(64),"day":6,"positions":[0,0,0],
            "columns":["gross","fee","net","free","earned","day"],"rows":[[20,1,19,0,19,6]],
            "purchase":{"payment":"paid","v":1,"quote_id":quote,"orders":3,"content":"unchecked",
                "submission":"unproven","funding":"unverified","retry_payment":false}});
        let review = || Review::compile(&host, &input).unwrap();
        let ticket = review().ticket();
        let query = review()
            .resume(&ticket, &json!(["buy", "after_commit", null]))
            .unwrap();
        let pin = review()
            .witness(&ticket, &query, page["revision"].as_str().unwrap(), &page)
            .unwrap();
        let mut a = fresh();
        let res = a
            .request(&json!([
                63,
                ["run", "receipt_rows", [host, input, ticket, pin, page]],
                2048
            ]))
            .unwrap();
        let rows = &res[1]["data"];
        assert_eq!(rows[0]["paid"], 3);
        assert_eq!(rows[0]["content"], "unchecked");
        let mut slots = vec![];
        for (i, binding) in [A, B, C].into_iter().enumerate() {
            let order = rows[i + 1][0].as_str().unwrap().parse::<u64>().unwrap();
            assert_eq!(rows[i + 1][1], page["rows"][0]);
            let fact = run(
                &mut a,
                "use_payment",
                json!([order, [[rows[0]["reported"], binding]]]),
            );
            assert_eq!(fact["use"], "unknown");
            slots.push(fact["paid"].clone());
        }
        assert_eq!(slots, [json!(A), json!(B), json!(C)]);

        for mask in 0..8 {
            let mut a = fresh();
            let expected: Vec<_> = (0..3).filter(|i| mask & (1 << i) == 0).collect();
            let trace: Vec<_> = slots
                .iter()
                .enumerate()
                .map(|(i, b)| {
                    let op = if mask & (1 << i) != 0 { "use" } else { "read" };
                    json!([i + 1, op, b])
                })
                .collect();
            let events = run(&mut a, "use_host", json!([trace, [[4, "use", A]]]));
            for cut in 0..=3 {
                let start = run(&mut a, "use_host", json!([&trace[..cut], []]));
                let partial = run(&mut a, "use_resume", json!([slots, start, null, []]));
                let mut resumed = fresh();
                let args = json!([slots, events, partial["checkpoint"], []]);
                let next = run(&mut resumed, "use_resume", args.clone());
                assert_eq!(next["pending"], json!(expected));
                assert_eq!(next["cursor"], json!(expected.first()));
                let missing: Vec<_> = expected.iter().map(|&i| &slots[i]).collect();
                assert_eq!(run(&mut resumed, "use_missing", args), json!(missing));
            }
        }
    }

    #[test]
    fn a_full_dependency_chain_accepts_the_limit_and_never_evicts_seen_events() {
        let mut a = fresh();
        let mut slots: Vec<_> = (1..=256).map(|i| [i, 1_000_000_000, 2, 3]).collect();
        let events: Vec<_> = slots.iter().map(|&b| (b[0], b)).collect();
        let edges: Vec<_> = (1..256).map(|i| [i, i - 1]).collect();
        let args = json!([slots, events, null, edges]);
        assert_eq!(run(&mut a, "use_missing", args), json!([]));
        invalid(&mut a, "use_dedup", json!([events, [[257, A]]]));
        invalid(&mut a, "use_dedup", json!([events, [[256, A]]]));
        let mut a = fresh();
        let save = json!(["run", "use_resume", [slots, events, null, edges]]);
        let response = a.request(&json!([63, save, 4096])).unwrap();
        assert_eq!(response[1]["next"]["at"], 0);
        let path = json!([response[1]["next"]["get"], 0, "preview", "checkpoint"]);
        let all: Vec<_> = (0..256).collect();
        for changed in [false, true] {
            if changed {
                slots[255][3] += 1;
            }
            let params = json!([slots,events,{"2":path},edges]);
            let check = json!(["scoped", "use_route", params, [[2, path]]]);
            let reply = a.request(&json!([63, check, 4096])).unwrap();
            let expected = if changed {
                json!([[2, [], all]])
            } else {
                json!([[2, all, []]])
            };
            assert_eq!(reply[1]["data"][0]["preview"], expected, "{reply}");
        }
    }
}
