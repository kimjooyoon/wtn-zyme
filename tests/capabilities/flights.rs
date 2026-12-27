mod flights {
    use super::*;
    use wtn_zyme::recovery::{ReadPlan, Review};

    fn fixture() -> (Value, Value, Value) {
        let host = json!(["a".repeat(64), "user"]);
        let pin = json!([host, "b".repeat(64)]);
        let mut rows = vec![];
        for op in ["commit_exact", "reuse_exact", "commit_exact"] {
            let input = json!([op, ["p", "q"], 2]);
            let token = Review::compile(&host, &input).unwrap().ticket();
            rows.push(json!([input, token]));
        }
        let mut foreign = rows[0].clone();
        foreign[1][2] = json!("f".repeat(64));
        rows.push(foreign);
        let query = json!({"name":"earnings","arguments":{"ids":["p","q"],"who":"user","revision":"latest","summary":true,"cost":2}});
        (pin, json!(rows), query)
    }

    #[test]
    fn ordered_scope_and_observation_equivalence() {
        let (binding, reviews, query) = fixture();
        let mut events = Vec::new();
        let mut expected = Vec::new();
        for (i, review) in reviews.as_array().unwrap().iter().enumerate() {
            for cut in [
                "before_append",
                "after_append",
                "after_commit",
                "unknown",
                "settled",
            ] {
                for reply in [
                    Value::Null,
                    json!({"outcome":"unknown"}),
                    json!({"status":"durability_uncertain"}),
                    json!({"status":"revision_uncertain"}),
                    json!({"status":"paid"}),
                ] {
                    for actions in [
                        None,
                        Some(json!([])),
                        Some(json!([query,{"name":"buy"}])),
                        Some(json!([{"name":"buy"}])),
                    ] {
                        let obs = json!([review[0][0], cut, reply]);
                        let mut event = json!([i, obs]);
                        let mut args = json!([binding[0], review[0], review[1], obs]);
                        let name = if let Some(a) = actions {
                            args.as_array_mut().unwrap().push(a.clone());
                            event.as_array_mut().unwrap().push(a);
                            "safe_followups"
                        } else {
                            "recover_read"
                        };
                        let old = Agent::preview_task(&json!(name), &args).unwrap();
                        assert_eq!(old[0]["retry"], false);
                        expected.push(old[0]["read"].clone());
                        events.push(event);
                    }
                }
            }
        }
        let reply = fresh()
            .request(&json!([72, binding, reviews, events]))
            .unwrap();
        assert_eq!(reply[0], 72);
        assert_eq!(reply[1], binding);
        assert_eq!(reply[2], json!([query, query]));
        assert_eq!(
            reply[4],
            json!({"dispatch":false,"retry":false,"authority":[]})
        );
        let slots = reply[3].as_array().unwrap();
        assert_eq!(slots.len(), expected.len());
        for (i, (slot, original)) in slots.iter().zip(expected).enumerate() {
            if original.is_null() {
                assert!(slot.is_null());
            } else {
                assert_eq!(slot, &json!(usize::from(i / 100 == 1)));
                assert_eq!(original, reply[2][slot.as_u64().unwrap() as usize]);
            }
        }
    }

    #[test]
    fn changed_host_ticket_page_query_and_revision_cannot_join() {
        let (binding, reviews, query) = fixture();
        let obs = json!(["commit_exact", "after_commit", null]);
        let events = json!([[0, obs, []], [2, obs], [0, obs], [3, obs], [1, obs]]);
        let plan = ReadPlan::compile(&binding, &reviews, &events).unwrap();
        let page = json!({"revision":binding[1]});
        let answers = [(&query, &page)];
        assert_eq!(plan.reads(&binding).unwrap(), std::slice::from_ref(&query));
        assert_eq!(
            plan.route(&binding, &answers).unwrap(),
            &[None, Some(0), Some(0), None, None]
        );
        assert!(plan.route(&binding, &[]).is_none());
        assert!(plan.route(&binding, &[answers[0], answers[0]]).is_none());
        assert!(
            plan.route(&binding, &[(&query, &json!({"revision":"f".repeat(64)}))])
                .is_none()
        );
        assert!(
            plan.route(&binding, &[(&json!({"name":"buy"}), &page)])
                .is_none()
        );
        for (p, replacement) in [
            ("/0/0", "c".repeat(64)),
            ("/0/1", "foreign".into()),
            ("/1", "d".repeat(64)),
        ] {
            let mut live = binding.clone();
            *live.pointer_mut(p).unwrap() = replacement.into();
            assert!(plan.reads(&live).is_none());
            assert!(plan.route(&live, &answers).is_none());
        }
    }

    #[test]
    fn grouped_reads_are_bounded_and_discoverable() {
        let (binding, reviews, _) = fixture();
        let event = json!([0, ["commit_exact", "unknown", null]]);
        let mut a = fresh();
        let show = all(&mut a, json!(["show", "recover_batch"]));
        assert_eq!(show[1]["wire"][0], 72);
        assert_eq!(show[1]["dispatch"], false);
        let frame = |events: Value| json!([72, binding, reviews, events]);
        let answer = a.request(&frame(json!(vec![&event; 4096]))).unwrap();
        assert_eq!(answer[2].as_array().unwrap().len(), 1);
        assert_eq!(answer[3].as_array().unwrap().len(), 4096);
        for events in [
            json!([]),
            json!(vec![&event; 4097]),
            json!([[0, event[1], null]]),
            json!([[4, event[1]]]),
            json!([[0, event[1], ["a".repeat(1 << 18)]]]),
            json!([[0, event[1], [], true]]),
        ] {
            assert!(a.request(&frame(events)).is_err());
        }
        assert!(
            a.request(&json!([72, [binding[0], "latest"], reviews, [event]]))
                .is_err()
        );
    }
}
