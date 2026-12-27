mod grants {
    use super::*;
    use wtn_zyme::grants::{Order, Page, Plan, READ, ResolvedInput, Stamp};

    fn args() -> Value {
        json!([
            [41, 71, 3, 5],
            [
                [10, 6, 3, 2, 99, 1],
                [11, 6, 1, 2, 99, 1],
                [11, 6, 1, 2, 99, 1],
                [12, 6, 1, 2, 99, 0]
            ],
            [[11, 80, 6, 1, 3, 11]],
            [41, 71, 3, 6],
            [[11, 81, 6, 1, 3, 11], [12, 82, 6, 1, 3, 12]],
            [41, 71, 3, 6],
            [10, 11, 12],
            15
        ])
    }
    fn run(id: u64, args: &Value) -> Value {
        let mut agent = fresh();
        let schema = all(&mut agent, json!(["show", id]));
        let name = &schema[1]["args"][1];
        let n = schema[1]["args"][2].as_array().unwrap().len();
        assert_eq!(schema[1]["authority"], "none");
        assert_eq!(all(&mut agent, json!(["search", name]))[0][0], id);
        let params = if id == 786 {
            json!([args[0], args[3]])
        } else {
            json!(&args.as_array().unwrap()[..n])
        };
        let out = agent
            .request(&json!([63, ["run", name, params], 2048]))
            .unwrap();
        let view = &out[1]["data"][0];
        assert_eq!(view["authority"], "none", "{name}: {out}");
        assert_eq!(view["dispatch"], false);
        view["preview"].clone()
    }

    #[test]
    fn plan_with_direct_delegated_and_future_reuse_preserves_pin_and_slot_order() {
        let a = args();
        let expected = [
            json!(3),
            json!([[10], [11, 12], []]),
            json!([[10, "party"], [11, ["named", 80]], [12, "missing"]]),
            json!([5, [11]]),
            json!([[10, "party"], [11, "both"], [11, "both"], [12, "future"]]),
            json!([true, [true, true, true, false]]),
            json!(false),
            json!([0, 0, 0, null]),
            json!([[10, 0], [11, 0], [11, 0], [12, null]]),
            json!([[10, 1, 14], [11, 1, 14], [11, 1, 14], [12, 0, 15]]),
        ];
        for (i, e) in expected.iter().enumerate() {
            assert_eq!(run(i as u64 + 780, &a), *e);
        }
    }
    #[test]
    fn cannot_copy_from_a_matching_offset_or_unlock_future_revoked_or_unwitnessed_orders() {
        let mut a = args();
        a[4] = json!([]);
        assert_eq!(run(784, &a)[1][1], "revoked");
        assert_eq!(run(787, &a), json!([0, null, null, null]));
        a[4] = args()[4].clone();
        a[6] = json!([11]);
        assert_eq!(run(787, &a), json!([null, 1, 1, null]));
        a[6] = json!([]);
        assert_eq!(run(787, &a), json!([null, null, null, null]));
        for (i, n, why) in [
            (1, 11, "source"),
            (2, 7, "need"),
            (3, 3, "payer"),
            (4, 1, "maker"),
            (5, 12, "source"),
        ] {
            let mut b = args();
            b[2][0][i] = json!(n);
            assert_eq!(run(782, &b)[1][1], why);
            assert_eq!(run(787, &b)[1], Value::Null);
        }
    }
    #[test]
    fn neither_a_role_string_nor_a_stale_scope_can_release_a_slot() {
        let mut agent = fresh();
        for v in [
            json!("payer"),
            json!({"actor":3}),
            json!([41, 71, "maker", 5]),
            json!([41, 0, 3, 5]),
        ] {
            let r = agent
                .request(&json!([63, ["run", "reader_scope", [v]], 512]))
                .unwrap();
            assert_eq!(r[1]["fault"], "shape");
            assert!(r[1].get("data").is_none());
        }
        for (j, i, v) in [
            (3, 0, 44),
            (3, 1, 72),
            (3, 2, 0),
            (5, 0, 7),
            (5, 1, 7),
            (5, 2, 1),
            (5, 3, 7),
        ] {
            let mut a = args();
            a[j][i] = json!(v);
            assert_eq!(run(785, &a), json!([false, [false, false, false, false]]));
            if j == 3 {
                assert_eq!(run(786, &a), true);
            }
        }
        for who in [0, 4, 5] {
            let mut a = args();
            for j in [0, 3, 5] {
                a[j][2] = json!(who);
            }
            assert_eq!(run(787, &a), json!([null, null, null, null]));
            assert_eq!(
                run(788, &a),
                json!([[10, null], [11, null], [11, null], [12, null]])
            );
        }
        let mut a = args();
        a[3][3] = json!(3);
        a[5][3] = json!(3);
        assert_eq!(run(785, &a)[0], false);
    }
    #[test]
    fn duplicate_inputs_mixed_orders_unrequested_witnesses_and_oversize_batches_are_invalid() {
        let mut a = fresh();
        for (i, v) in [
            (1, json!([[10, 6, 3, 2, 99, 1], [10, 6, 1, 2, 99, 1]])),
            (1, json!(vec![json!([10, 6, 3, 2, 99, 1]); 257])),
            (2, json!([[11, 80, 6, 1, 3, 11], [11, 83, 6, 1, 3, 11]])),
            (4, json!([[70, 81, 6, 1, 3, 70]])),
            (6, json!([11, 11])),
            (6, json!([42])),
            (7, json!(4294967296u64)),
        ] {
            let mut x = args();
            x[i] = v;
            let r = a
                .request(&json!([63, ["run", "reader_effects", x], 1024]))
                .unwrap();
            assert_eq!(r[1]["fault"], "shape", "{i}: {r}");
            assert!(r[1].get("data").is_none());
        }
    }
    #[test]
    fn native_issuer_intersection_survives_all_effects_and_identity_changes() {
        let order = Order {
            id: 7,
            need: 1,
            payer: 1,
            maker: 2,
            body_key: 77,
            disputed: true,
        };
        let orders = [order; 256];
        for actor in 0..=4 {
            let at = Stamp {
                market: 1,
                session: 2,
                actor,
                revision: 3,
            };
            let edges = [ResolvedInput {
                input: 7,
                consumer: 8,
                need: 1,
                payer: 1,
                named: 3,
                resolved: 7,
            }];
            for bits in 0u32..32 {
                let present = |i| {
                    if bits & (1u32 << i) != 0u32 {
                        &edges[..]
                    } else {
                        &[]
                    }
                };
                let plan = Plan::prepare(
                    Page {
                        at,
                        inputs: present(0),
                    },
                    &orders,
                )
                .unwrap();
                assert_eq!(
                    plan.recheck().count(),
                    usize::from(actor == 3 && bits & 1 != 0)
                );
                let now = Stamp {
                    revision: 3 + u64::from(bits & 4 != 0),
                    ..at
                };
                let mask = if bits & 8 != 0 { u32::MAX } else { !READ };
                let reply = plan
                    .seal(
                        Page {
                            at,
                            inputs: present(1),
                        },
                        now,
                        if bits & 16 != 0 { &[7] } else { &[] },
                        mask,
                    )
                    .unwrap();
                let expected =
                    bits & 28 == 24 && (actor == 1 || actor == 2 || (actor == 3 && bits & 3 == 3));
                for v in reply.slots {
                    assert_eq!(v.literal, expected.then_some(0));
                    assert_eq!(v.allowed, u32::from(expected));
                    assert_eq!(v.denied | v.allowed, mask);
                    assert_eq!(v.allowed & v.denied, 0);
                }
            }
        }
    }
}
