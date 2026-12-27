mod recheck {
    use super::*;
    use sha2::{Digest, Sha256};

    fn sha(raw: &[u8]) -> String {
        hex::encode(Sha256::digest(raw))
    }

    fn text_rule(id: u64, text: &str) -> Value {
        let token = format!("check-{}", sha(text.as_bytes()));
        json!([id, token, 5, "tested", text])
    }

    fn sample(raw: &[u8]) -> Value {
        let d = sha(raw);
        let p = json!([1, 2, 3, 4]);
        json!([
            [1, 2, 3, 4, 5],
            [[1, d, raw.len(), 0]],
            [
                [1, format!("sha256-{d}"), 5, "tested", null],
                text_rule(2, "has x"),
                text_rule(3, "lacks x"),
                [4, format!("sha256-{}", sha(b"ff")), 5, "tested", null],
                [5, format!("check-{}", sha(b"\0asm")), 5, "tested", null]
            ],
            [[11, 1, 9001, 1, [1, 1], 2]],
            [p, p, p, [[11, 1, 1, 1]]],
            [],
            [4096, 4096],
            [[11, hex::encode(raw)]],
            [0, 4096],
            []
        ])
    }

    fn invoke(id: u64, input: &Value) -> Value {
        let mut agent = fresh();
        let schema = all(&mut agent, json!(["show", id]));
        let name = &schema[1]["args"][1];
        let n = schema[1]["args"][2].as_array().unwrap().len();
        let mut p = input.as_array().unwrap()[..n].to_vec();
        if id == 824 {
            p[6] = input[6][0].clone();
        }
        let mut result = agent.request(&json!([63, ["run", name, p], 4096])).unwrap()[1].take();
        if result.get("fault").is_some() {
            return result;
        }
        let view = if result["data"].is_array() {
            result["data"][0].take()
        } else {
            let mut encoded = String::new();
            while result["next"].is_object() {
                let mut next = result["next"].take();
                next["tokens"] = json!(4096);
                next["remaining"] = json!(16384);
                result = agent.tool(&next);
                let part = result["part"]
                    .as_str()
                    .unwrap_or_else(|| panic!("{result}"));
                encoded.push_str(part);
            }
            serde_json::from_str(&encoded).unwrap()
        };
        assert_eq!(view["authority"], "none");
        assert_eq!(view["dispatch"], false);
        view["preview"].clone()
    }

    #[test]
    fn graph_and_zero_budget_paid_proof_agree_on_original_subjects() {
        let mut agent = fresh();
        for id in 820..830 {
            let schema = all(&mut agent, json!(["show", id]));
            let name = &schema[1]["args"][1];
            assert_eq!(all(&mut agent, json!(["search", name]))[0][0], id);
            assert_eq!(schema[1]["authority"], "none");
            assert_eq!(schema[1]["dispatch"], false);
            let edges = all(&mut agent, json!(["edges", id, "requires"]));
            let prior = edges
                .iter()
                .filter_map(|e| e[2].as_u64())
                .filter(|v| (820..830).contains(v))
                .collect::<Vec<_>>();
            let dependency = if id == 827 { 825 } else { id - 1 };
            assert_eq!(prior, (id > 820).then_some(dependency).as_slice());
        }
        let mut a = sample(b"x");
        a[3] = json!([
            [11, 1, 9001, 1, [1, 1], 1],
            [11, 1, 9001, 1, [1, 1], 1],
            [12, 1, null, 1, [1, 1], 1],
            [13, 0, 9001, 1, [1, 1], 1],
            [14, 1, 9001, 1, [2, 1], 1],
            [15, 1, 9001, 1, [1, 4], 4]
        ]);
        a[4][3] = json!([]);
        a[6] = json!([0, 0]);
        assert_eq!(
            invoke(820, &a),
            json!([
                [11, "subject", 1],
                [11, "subject", 1],
                [12, "pending", "no_origin"],
                [13, "pending", "unpaid"],
                [14, "pending", "proof_version"],
                [15, "pending", "proof_body"]
            ])
        );
        assert_eq!(
            invoke(821, &a),
            json!([[[11, 1], [11, 1]], [[12, 1], [13, 1], [14, 1], [15, 4]], 0])
        );
        assert_eq!(invoke(824, &a), json!([[], []]));
        assert_eq!(invoke(828, &a)[0][0], json!([11, 1, "paid", 0]));
    }

    #[test]
    fn proof_kind_and_version_changes_invalidate_shortcuts_and_tickets() {
        let mut a = sample(b"x");
        a[2][4][1] = a[2][1][1].clone();
        a[3][0][4] = json!([1, 5]);
        assert_eq!(invoke(821, &a)[0], json!([]));
        a[6] = json!([0, 0]);
        a[9] = invoke(825, &a)[1].take();
        a[6] = json!([1, 1]);
        assert_eq!(invoke(829, &a)[0][0][2], "matched");
        a[2][4][4] = json!("has x");
        assert_eq!(invoke(829, &a)[0][0][2], "pending");
        a[2][4][4] = Value::Null;
        a[1][0][0] = json!(2);
        a[3][0][3] = json!(2);
        a[3][0][4][0] = json!(2);
        assert_eq!(invoke(829, &a)[0][0][2], "pending");
    }

    #[test]
    fn fresh_order_visibility_precedes_replayed_verdict_and_policy() {
        let mut a = sample(b"x");
        a[3].as_array_mut()
            .unwrap()
            .push(json!([12, 1, 9001, 1, null, 2]));
        a[4][3] = json!([[11, 1, 1, 1], [12, 1, 0, 1]]);
        let key = invoke(822, &a)[0][3].take();
        assert_eq!(key.as_str().unwrap().len(), 64);
        a[5] = json!([[key, 1, "failed"]]);
        assert_eq!(
            invoke(823, &a),
            json!([[11, 2, "mismatch", null], [12, 2, "pending", null]])
        );
        a[5][0][2] = json!("tested");
        a[4][3][1][2] = json!(1);
        assert_eq!(invoke(823, &a)[1][2], "matched");
        assert_eq!(invoke(826, &a)[1][2], "pending");
        for i in 1..4 {
            let mut b = a.clone();
            b[4][3][0][i] = json!(0);
            assert_eq!(invoke(823, &b)[0], json!([11, 2, "pending", null]));
        }
        for (path, v, expected) in [
            ("/4/2/3", json!(5), "pending"),
            ("/0/4", json!(4), "pending"),
            ("/1/0/3", json!(1), "pending"),
            ("/2/1/3", json!("proved"), "pending"),
            ("/5/0/1", json!(0), "recheck"),
            ("/3/0/5", json!(3), "recheck"),
            ("/5/0/2", json!("assumed"), "recheck"),
            ("/2/1/3", json!("assumed"), "recheck"),
        ] {
            let mut b = a.clone();
            *b.pointer_mut(path).unwrap() = v;
            assert_eq!(invoke(823, &b)[0][2], expected, "{path}");
        }
        a[0][3] = json!(5);
        for i in 0..3 {
            a[4][i][3] = json!(5);
        }
        assert_eq!(invoke(823, &a)[0][2], "recheck");
    }

    #[test]
    fn original_octets_and_source_hash_precede_utf8_or_digest_decisions() {
        let mut a = sample(&[255]);
        a[3] = json!([
            [11, 1, 9001, 1, null, 1],
            [11, 1, 9001, 1, null, 4],
            [11, 1, 9001, 1, null, 2]
        ]);
        assert_eq!(
            invoke(826, &a),
            json!([[11, 1, "matched"], [11, 4, "mismatch"], [11, 2, "pending"]])
        );
        assert_eq!(invoke(827, &a)[2], json!([11, 2, "pending", 0]));
        let mut cached = a.clone();
        cached[5] = json!([[invoke(822, &a)[0][3], 1, "tested"]]);
        assert_eq!(invoke(826, &cached)[0][2], "matched");
        assert_eq!(invoke(827, &cached)[0][2], "pending");
        let mut paid = sample(b"x");
        paid[3][0][5] = json!(1);
        assert_eq!(invoke(827, &paid)[0][2], "pending");
        for replacement in ["6666", "78", ""] {
            a[7][0][1] = json!(replacement);
            assert_eq!(invoke(826, &a)[0][2], "pending");
        }
        let mut b = sample("x\u{fffd}".as_bytes());
        assert_eq!(invoke(827, &b)[0], json!([11, 2, "admitted", 1]));
        b[3][0][5] = json!(5);
        assert_eq!(invoke(827, &b)[0], json!([11, 5, "pending", 0]));
        assert_eq!(invoke(824, &b), json!([[], []]));
        let mut c = sample(b"x\nx");
        c[2][1] = text_rule(2, "starts x; each ends x; words=2; bytes>=3; lines=2");
        c[8] = json!([2, 16]);
        let short = invoke(828, &c);
        assert_eq!(short[0][0][2], "pending");
        assert_eq!(short[2], 1);
        c[8][1] = json!(17);
        assert_eq!(invoke(828, &c)[0][0], json!([11, 2, "matched", 15]));
    }

    #[test]
    fn whole_bodies_then_one_shared_meter_and_a_bound_resume() {
        let mut a = sample(b"xx");
        a[3] = json!([
            [11, 1, 9, 1, null, 2],
            [12, 1, 10, 1, null, 2],
            [13, 1, 9, 1, null, 2]
        ]);
        a[4][3] = json!([[11, 1, 1, 1], [12, 1, 1, 1], [13, 1, 1, 1]]);
        a[7] = json!([[11, "7878"], [12, "7878"]]);
        a[6] = json!([2, 3]);
        let prefix = invoke(825, &a);
        assert_eq!(prefix[0], json!([[11, [0, 2]]]));
        assert_eq!(prefix[1][0][0], 12);
        assert_eq!(prefix[2], 2);
        assert_eq!(prefix[3], 4);
        a[6][1] = prefix[3].clone();
        let full = json!([[[11, [0, 2]], [12, [1]]], [], 4, null]);
        assert_eq!(invoke(825, &a), full);
        a[9] = prefix[1].clone();
        a[8] = json!([0, 2]);
        let sparse = invoke(829, &a);
        assert_eq!(sparse[0][0][2], "pending");
        assert_eq!(sparse[0][1], json!([12, 2, "matched", 2]));
        assert_eq!(sparse[0][2][2], "pending");
        assert_eq!(sparse[3], json!([]));
        a[9][0][0] = json!(11);
        assert_eq!(invoke(829, &a)[1], 0);
        a[9] = json!([]);
        assert_eq!(invoke(829, &a)["fault"], "shape");
        a[8] = json!([2, 3]);
        let stopped = invoke(828, &a);
        assert_eq!(stopped[1], 2);
        assert_eq!(stopped[2], 3);
        let rows = stopped[0].as_array().unwrap();
        assert!(rows.iter().all(|r| r[2] == "pending"));
        a[9] = stopped[3].clone();
        a[8] = json!([2, 6]);
        let ok = invoke(829, &a);
        let matched = json!([
            [11, 2, "matched", 2],
            [12, 2, "matched", 2],
            [13, 2, "matched", 0]
        ]);
        assert_eq!(ok, json!([matched, 6, 0, []]));
        a[4][3][1][2] = json!(0);
        a[3][2][4] = json!([1, 2]);
        assert_eq!(
            invoke(829, &a)[0],
            json!([
                [11, 2, "matched", 2],
                [12, 2, "pending", 0],
                [13, 2, "pending", 0]
            ])
        );
        for (path, v) in [
            ("/3/0/2", json!(20)),
            ("/3/0/5", json!(3)),
            ("/9/0/2", json!("0".repeat(64))),
        ] {
            let mut b = a.clone();
            *b.pointer_mut(path).unwrap() = v;
            assert_eq!(invoke(829, &b)[0][0][2], "pending");
        }
    }

    #[test]
    fn cached_and_duplicate_aliases_do_not_displace_one_of_4096_reads() {
        let mut a = sample(b"x");
        let key = invoke(822, &a)[0][3].take();
        let mut claims = vec![];
        let mut grants = vec![];
        for i in 1..=4097 {
            claims.push(json!([i, 1, i + 20000, 1, null, 2]));
            grants.push(json!([i, 1, 1, 1]));
            if i % 128 == 0 {
                claims.push(json!([5000 + i, 1, 9001, 1, null, 2]));
                grants.push(json!([5000 + i, 1, 1, 1]));
            }
        }
        claims.push(json!([9999, 1, 20001, 1, null, 3]));
        grants.push(json!([9999, 1, 1, 1]));
        a[3] = Value::Array(claims);
        a[4][3] = Value::Array(grants);
        a[5] = json!([[key, 1, "tested"]]);
        a[6][0] = json!(4097);
        let b = invoke(824, &a);
        let groups = b[0].as_array().unwrap();
        assert_eq!(groups.len(), 4096);
        for (i, group) in groups.iter().enumerate() {
            assert_eq!(group[0], i + 1);
        }
        assert_eq!(groups[0][1], json!([0, 4129]));
        assert_eq!(b[1].as_array().unwrap().len(), 1);
        assert_eq!(b[1][0][0], 4097);
    }

    #[test]
    fn invalid_typed_inputs_never_return_a_partial_view() {
        for (path, v) in [
            ("/0/2", json!("maker")),
            ("/0/3", json!(1_000_000_001)),
            ("/1/0/1", json!("A".repeat(64))),
            ("/1/0/2", json!(4097)),
            ("/2/0/1", json!("sha256-x")),
            ("/2/1/4", json!("has y")),
            ("/2/1", text_rule(2, "has x;run now")),
            ("/2/1", text_rule(2, "each each has x")),
            ("/2/1", text_rule(2, "bytes > 4")),
            ("/2/1", text_rule(2, "has x\n")),
            ("/2/1/3", json!("ok")),
            ("/3/0/0", json!(0)),
            ("/3/0/1", json!(true)),
            ("/3/0/2", json!("ff")),
            ("/3/0/4", json!(1)),
            ("/3/0/5", json!(9)),
            (
                "/3",
                json!([[11, 1, 1, 1, null, 2], [11, 1, 2, 1, null, 2]]),
            ),
            ("/4/3", json!([[11, 1, 1, 1], [11, 1, 1, 1]])),
            ("/4/3/0/3", json!(2)),
            ("/5", json!([["0".repeat(64), 1, "pass"]])),
            ("/6/1", json!(-1)),
            ("/7", json!([[9001, "78"]])),
            ("/7/0/1", json!("ff0")),
            ("/7/0/1", json!("FF")),
            ("/7/0/1", json!("00".repeat(4097))),
            ("/8", json!([10, 9])),
        ] {
            let mut a = sample(b"x");
            *a.pointer_mut(path).unwrap() = v;
            let fault = invoke(828, &a);
            assert_eq!(fault["fault"], "shape", "{path}: {fault}");
            assert!(fault.get("data").is_none());
        }
    }

    #[test]
    fn replay_input_checks_8177d81_and_wtn_require_d173af7() {
        let mut observed = String::new();
        let mut counts = [0usize; 4];
        for n in [1, 64, 1024, 4096] {
            for byte in [b'x', b'y', 255] {
                let raw = vec![byte; n];
                for proved in [false, true] {
                    for want in 1..=4 {
                        for (allowed, bytes, work) in
                            [(0, n, n), (1, n - 1, n), (1, n, n - 1), (1, n, n)]
                        {
                            let mut a = sample(&raw);
                            if !proved {
                                a[3][0][4] = Value::Null;
                            }
                            a[3][0][5] = json!(want);
                            a[4][3][0][2] = json!(allowed);
                            a[6] = json!([1, bytes]);
                            a[8] = json!([0, work]);
                            let result = invoke(828, &a);
                            let state = result[0][0][2].as_str().unwrap();
                            let names = ["paid", "matched", "mismatch", "pending"];
                            counts[names.iter().position(|v| *v == state).unwrap()] += 1;
                            observed.push_str(state);
                            observed.push('\n');
                        }
                    }
                }
            }
        }
        assert_eq!(counts, [48, 40, 64, 232]);
        assert_eq!(
            sha(observed.as_bytes()),
            "0045952101ca13be436f61ef3c1a66d24eaed7779a3628db6e8c716a01cd795b"
        );
    }
}
