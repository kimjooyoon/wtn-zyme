mod crash {
    use super::*;

    include!("crash/replay.rs");

    fn history() -> String {
        "a".repeat(64)
    }

    fn raw(agent: &mut Agent, op: &str, args: Value) -> Value {
        agent
            .request(&json!([63, ["run", op, args], 4096]))
            .unwrap()[1]
            .take()
    }

    fn preview(op: &str, args: Value) -> Value {
        let mut agent = fresh();
        let mut reply = raw(&mut agent, op, args);
        assert_eq!(reply["n"], 1, "{reply}");
        let view = if reply["data"].is_array() {
            reply["data"][0].take()
        } else {
            let mut encoded = String::new();
            while reply["next"].is_object() {
                let mut page = reply["next"].take();
                page["tokens"] = json!(4096);
                page["remaining"] = json!(16384);
                reply = agent.tool(&page);
                encoded.push_str(reply["part"].as_str().unwrap());
            }
            serde_json::from_str(&encoded).unwrap()
        };
        assert_eq!(view["dispatch"], false);
        assert_eq!(view["authority"], "none");
        view["preview"].clone()
    }

    fn invalid(op: &str, args: Value) {
        let result = raw(&mut fresh(), op, args);
        assert_eq!(result["fault"], "shape", "{result}");
        assert!(result.get("data").is_none());
    }

    fn pair(flush: usize) -> Value {
        json!([
            25,
            flush,
            [[7, 17, 2, "0001"], [7, 18, 3, "ff8866"], [7, 0, 2, "0002"]]
        ])
    }

    #[test]
    fn each_header_payload_and_marker_cut_keeps_exactly_the_flushed_complete_prefix() {
        for cut in 0..=25 {
            for (seen, flush) in [(cut, 0), (cut, cut), (25, cut)] {
                let mut input = pair(flush);
                input[0] = json!(seen);
                let safe = [0, 8, 17, 25]
                    .into_iter()
                    .rev()
                    .find(|i| *i <= flush)
                    .unwrap();
                assert_eq!(
                    preview("crash_prefix", json!([input])),
                    json!(["prefix", safe, seen - safe])
                );
            }
            let group = preview("crash_group", json!([pair(cut), history()]));
            if cut == 25 {
                assert_eq!(group[0], "0001ff8866");
                assert_eq!(group[1], json!([[17, 2], [18, 5]]));
                assert_eq!(group[2], json!([]));
                assert_eq!(group[3][1], 25);
            } else {
                let withheld = match cut {
                    0..=7 => json!([]),
                    8..=16 => json!([17]),
                    _ => json!([17, 18]),
                };
                assert_eq!(group[0], "");
                assert_eq!(group[1], json!([]));
                assert_eq!(group[2], withheld);
                assert_eq!(group[3][1], 0);
            }
        }
    }

    #[test]
    fn interior_damage_is_never_skipped_even_when_the_next_group_is_intact() {
        let mut v = pair(25);
        v[2].as_array_mut()
            .unwrap()
            .extend([json!([2, 8, 1, "ab"]), json!([2, 0, 2, "0001"])]);
        v[0] = json!(40);
        v[1] = json!(40);
        assert_eq!(preview("crash_gap", json!([v])), json!(["clean", 40]));
        for (ptr, bad, at, reason) in [
            ("/2/1/2", json!(1), 8, "length"),
            ("/2/1/2", json!(65535), 8, "length"),
            ("/2/1/0", json!(2), 8, "group"),
            ("/2/1/1", json!(17), 8, "duplicate"),
            ("/2/2/3", json!("0001"), 17, "marker"),
            ("/2/3/1", json!(17), 25, "intent"),
            ("/2/3/0", json!(7), 25, "conflict"),
        ] {
            let mut damaged = v.clone();
            *damaged.pointer_mut(ptr).unwrap() = bad;
            let want = json!(["quarantine", at, reason]);
            assert_eq!(preview("crash_gap", json!([damaged])), want);
            assert_eq!(preview("crash_group", json!([damaged, history()])), want);
            assert_eq!(preview("crash_reply", json!([damaged, [2, 8]])), want);
        }
        v[1] = json!(8);
        v[2][1][2] = json!(65535);
        assert_eq!(
            preview("crash_prefix", json!([v])),
            json!(["prefix", 8, 32])
        );
    }

    #[test]
    fn no_reply_lookup_is_repeatable_neither_unknown_nor_unflushed_intents_are_retried() {
        for (flush, key, result) in [
            (25, [7, 17], json!(["recorded", "0001", false])),
            (25, [7, 18], json!(["recorded", "ff8866", false])),
            (25, [2, 17], json!(["hold", null, false])),
            (25, [7, 99], json!(["hold", null, false])),
            (24, [7, 17], json!(["hold", null, false])),
            (0, [7, 17], json!(["hold", null, false])),
        ] {
            let mut agent = fresh();
            for _ in 0..2 {
                let r = raw(&mut agent, "crash_reply", json!([pair(flush), key]));
                assert_eq!(r["data"][0]["preview"], result);
            }
        }
    }

    #[test]
    fn sparse_acknowledgements_are_order_independent_and_preserve_transitive_blocks() {
        let graph = json!([
            [17, "effect", []],
            [18, "effect", []],
            [19, "effect", []],
            [3, "pure", []],
            [4, "read", [17, 3]],
            [5, "pure", [18, 19]],
            [6, "pure", [4, 5]]
        ]);
        for ack in [json!([17, 3]), json!([3, 17]), json!([3, 18]), json!([3])] {
            let actual = preview("crash_frontier", json!([pair(25), ack, graph]));
            assert_eq!(
                actual,
                json!(["frontier", [3, 17, 18], [4], [[5, [19]], [6, [4, 5]]], [19]])
            );
        }
        let partial = preview("crash_frontier", json!([pair(25), [3, 4, 5], graph]));
        assert_eq!(
            partial,
            json!([
                "frontier",
                [3, 4, 5, 17, 18],
                [],
                [[5, [19]], [6, [5]]],
                [19]
            ])
        );
        for (flush, ack, lost) in [(24, 17, 17), (25, 19, 19)] {
            assert_eq!(
                preview("crash_frontier", json!([pair(flush), [ack], graph])),
                json!(["hold", "missing_commit", lost])
            );
        }
        for ack in [json!([18, 18]), json!([55]), json!([0])] {
            invalid("crash_frontier", json!([pair(25), ack, graph]));
        }
        for (ptr, bad) in [
            ("/1/0", json!(17)),
            ("/2/2", json!([3])),
            ("/0/1", json!("read")),
            ("/6/2", json!([4, 4])),
        ] {
            let mut g = graph.clone();
            *g.pointer_mut(ptr).unwrap() = bad;
            invalid("crash_frontier", json!([pair(25), [], g]));
        }
    }

    #[test]
    fn byte_differences_cover_each_intent_separately_and_label_unowned_trailing_data() {
        let serial = "f0".repeat(1024);
        let offsets = json!([[21, 509], [3, 1000], [42, 1024]]);
        let mut wrong = serial.clone();
        wrong.replace_range(1714..1716, "ee");
        assert_eq!(
            preview("crash_diff", json!([serial, wrong, offsets])),
            json!([[3, 857, 858]])
        );
        let truncated = "f0".repeat(508);
        assert_eq!(
            preview("crash_diff", json!([serial, truncated, offsets])),
            json!([[21, 508, 509], [3, 509, 1000], [42, 1000, 1024]])
        );
        assert_eq!(
            preview("crash_diff", json!(["aabb", "aabb30", [[2, 2]]])),
            json!([[null, 2, 3]])
        );
        assert_eq!(
            preview("crash_diff", json!([serial, serial, offsets])),
            json!([])
        );
        for bad in [
            json!([[2, 1]]),
            json!([[1, 1], [1, 2]]),
            json!([[1, 2], [2, 2]]),
            json!([[2, 3]]),
        ] {
            invalid("crash_diff", json!(["aabb", "ab", bad]));
        }
    }

    #[test]
    fn frames_reject_false_extents_noncanonical_hex_and_unbounded_inputs() {
        for (ptr, bad) in [
            ("/0", json!(26)),
            ("/1", json!(26)),
            ("/0", json!(24)),
            ("/2/0/1", json!(65536)),
            ("/2/0/2", json!(-1)),
            ("/2/0/3", json!("FF11")),
            ("/2/0/3", json!("123")),
            ("/2/0/3", json!("ff".repeat(1025))),
            ("/2", json!(vec![json!([1, 1, 1, "ab"]); 65])),
        ] {
            let mut input = pair(25);
            *input.pointer_mut(ptr).unwrap() = bad;
            invalid("crash_prefix", json!([input]));
        }
        invalid("crash_group", json!([pair(25), "F".repeat(64)]));
        invalid("crash_reply", json!([pair(25), [7, 0]]));
        invalid("crash_diff", json!(["a0".repeat(1025), "", [[1, 1025]]]));
    }
}
