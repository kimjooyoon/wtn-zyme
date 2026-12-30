mod award {
    use super::*;
    use sha2::{Digest, Sha256};
    use wtn_zyme::compile;

    mod original {
        include!("../original/review_rule.rs");
    }

    fn run(a: &mut Agent, name: &str, args: Value) -> Value {
        let page = a.request(&json!([63, ["run", name, args], 1024])).unwrap();
        let item = &page[1]["data"][0];
        assert!(
            page[1]["fault"].is_null() && page[1]["next"].is_null(),
            "{page}"
        );
        assert_eq!(item["authority"], "none");
        assert_eq!(item["dispatch"], false);
        item["preview"].clone()
    }

    fn ir(a: &mut Agent) -> Vec<u8> {
        let v = run(a, "review_ir", json!([1]));
        assert_eq!(v, wtn_zyme::review_ir());
        let bytes = include_bytes!("../original/review_rule.rs");
        assert_eq!(v["wtn"][0], "4ee044bb37d64620ce4a64ebd228492bf772362b");
        assert_eq!(v["wtn"][1], "src/bin/wtn-credit/review_rule.rs");
        assert_eq!(v["wtn"][2], hex::encode(Sha256::digest(bytes)));
        assert_eq!(v["retry"], false);
        serde_json::from_value(v["ir"].clone()).unwrap()
    }

    #[test]
    fn revision_scoped_discovery_is_pure_and_usable_from_a_bundle() {
        let mut a = fresh();
        for (id, key) in [
            (2160, "reward.review_revision"),
            (2161, "reward.review_program"),
            (2162, "reward.review_batch"),
        ] {
            let show = all(&mut a, json!(["show", format!("wtn-zyme#{key}")]));
            assert_eq!(show[0][0], id);
            assert_eq!(show[1]["retry"], false);
            assert_eq!(show[1]["authority"], "none");
        }
        let s = [7, 8, 1];
        let p = [7, 8, 2];
        let c = [7, 8, 3];
        let end = [7, 8, u64::MAX];
        let mut rows = vec![];
        let mut wanted = vec![];
        for (args, answer) in [
            (
                json!(["read", null, null]),
                json!(["hold",{"missing":["current","handle"]}]),
            ),
            (
                json!(["read", null, s]),
                json!(["hold",{"missing":["current"]}]),
            ),
            (
                json!(["read", s, null]),
                json!(["hold",{"missing":["handle"]}]),
            ),
            (json!(["read", s, s]), json!(["inspect", 1])),
            (json!(["read", s, [6, 8, 1]]), json!(["hold", "book"])),
            (json!(["reopen", s, [7, 6, 1]]), json!(["hold", "slot"])),
            (json!(["confirm", s, s]), json!(["hold", "closed"])),
            (json!(["reopen", s, s]), json!(["would_reopen", 2])),
            (json!(["read", p, p]), json!(["hold", "pending"])),
            (json!(["confirm", p, s]), json!(["hold", "revision"])),
            (json!(["confirm", p, p]), json!(["would_confirm", 3])),
            (json!(["read", c, s]), json!(["hold", "revision"])),
            (json!(["read", c, c]), json!(["inspect", 3])),
            (json!(["reopen", end, end]), json!(["hold", "exhausted"])),
        ] {
            assert_eq!(run(&mut a, "review_step", args.clone()), answer);
            rows.push(json!(["review_step", args]));
            wanted.push(json!([{"preview":answer,"dispatch":false,"authority":"none"}]));
        }
        rows.push(rows[3].clone());
        wanted.push(wanted[3].clone());
        assert_eq!(
            a.request(&json!([71, rows])).unwrap(),
            json!([71, 14, wanted])
        );
        for args in [
            json!(["feedback", s, s]),
            json!(["approve", s, s]),
            json!(["read", true, s]),
            json!(["confirm", p, p, true]),
            json!(["read", s, [7, 8, 0]]),
            json!(["read", null, "pending"]),
            json!(["reopen", p, [7, 8, 2, 0]]),
            json!(["read", s, [7, 8, 1.0]]),
        ] {
            assert!(a.request(&json!([71, [["review_step", args]]])).is_err());
        }
    }

    #[test]
    fn compiled_projection_preserves_positions_and_has_no_effect() {
        let mut agent = fresh();
        let mut rows = Vec::<[u64; 7]>::new();
        for rev in [0, 1, 2, 3, 1 << 63, u64::MAX - 1, u64::MAX] {
            for op in [0, 1, 2, u64::MAX] {
                rows.push([op, 1, 2, rev, 1, 2, rev]);
                rows.push([op, 1, 2, rev, 1, 2, rev ^ 1]);
            }
        }
        rows.resize(64, [0, 1, 2, 7, 1, 2, 7]);
        let want: Vec<_> = rows.iter().copied().map(reference).collect();
        let expected = json!({"values":want,"fused":true,"retry":false});
        assert_eq!(run(&mut agent, "review_batch", json!([rows])), expected);
        let task = json!("review_batch");
        let input = json!([rows]);
        let mut bad = input.clone();
        bad[0][63][6] = json!(false);
        assert_eq!(Agent::preview_task(&task, &bad).unwrap_err(), (27, 63));
        assert_eq!(
            Agent::preview_task(&task, &json!([[]])).unwrap_err(),
            (4, 0)
        );
        assert_eq!(
            Agent::preview_task(&task, &json!([[[]]])).unwrap_err(),
            (27, 0)
        );
        rows.push([0; 7]);
        assert_eq!(
            Agent::preview_task(&task, &json!([rows])).unwrap_err(),
            (4, 65)
        );
        assert_eq!(run(&mut agent, "review_batch", input), expected);
        let bundle = agent
            .request(&json!([71, [["review_batch", [[[2, 1, 2, 4, 1, 2, 4]]]]]]))
            .unwrap();
        assert_eq!(
            bundle[2][0][0],
            json!({"authority":"none","dispatch":false,
            "preview":{"fused":true,"values":[5],"retry":false}})
        );
    }

    fn reference([op, book, slot, rev, other, award, seen]: [u64; 7]) -> u64 {
        use original::Action::*;
        let Some(action) = [Read, Reopen, Confirm].get(op as usize).copied() else {
            return 0;
        };
        let bound = book != 0 && slot != 0 && (book, slot) == (other, award);
        original::step(rev, seen, bound, action).unwrap_or_default()
    }

    #[test]
    fn scalar_and_batch_match_the_original_rule_through_full_width_boundaries() {
        let bytecode = ir(&mut fresh());
        let plan = compile(&bytecode).unwrap();
        assert_eq!(
            (plan.arity(), plan.effects(), plan.reads().len()),
            (7, 0, 0)
        );
        let mut k = plan.kernel().unwrap();
        let mut words = vec![];
        let mut outputs = vec![];
        for rev in [
            0,
            1,
            2,
            3,
            4,
            (1 << 53) - 1,
            1 << 53,
            1 << 63,
            u64::MAX - 2,
            u64::MAX - 1,
            u64::MAX,
        ] {
            for seen in [0, rev, rev.wrapping_sub(1), rev.wrapping_add(1)] {
                for op in [0, 1, 2, 3, u64::MAX] {
                    for (book, slot, other, award) in [
                        (1, 2, 1, 2),
                        (1, 2, 1, 1),
                        (2, 1, 1, 1),
                        (0, 2, 0, 2),
                        (1, 0, 1, 0),
                    ] {
                        let args = [op, book, slot, rev, other, award, seen];
                        let want = reference(args);
                        assert_eq!(plan.eval_with(&args, &[]).unwrap(), [json!([0, want])]);
                        assert_eq!(k.apply(&args).unwrap(), [want]);
                        words.extend(args);
                        outputs.push(want);
                    }
                }
            }
        }
        let mut got = vec![u64::MAX; outputs.len()];
        k.batch(&words, &mut got).unwrap();
        assert_eq!(got, outputs);
    }
}
