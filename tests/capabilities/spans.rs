mod spans {
    use super::*;

    fn invoke(a: &mut Agent, op: &str, args: Value) -> Value {
        let q = json!([63, ["run", op, args], 4096]);
        a.request(&q).unwrap()[1].take()
    }

    fn run(a: &mut Agent, op: &str, args: Value) -> Value {
        let mut r = invoke(a, op, args);
        assert!(r["next"].is_null() && r["fault"].is_null(), "{op} {r}");
        assert_eq!(r["data"][0]["authority"], "none", "{op}: {r}");
        assert_eq!(r["data"][0]["dispatch"], false);
        r["data"][0]["preview"].take()
    }

    fn cases() -> Value {
        json!([
            [
                211,
                "span_split",
                ["000d0aff", [1, 2, 1]],
                [[0, 1], [1, 3], [3, 4]]
            ],
            [
                212,
                "span_stop",
                [4, [[0, 1, 1], [1, 4, 3]]],
                ["unconsumed", 1, 3, 4]
            ],
            [
                213,
                "span_map",
                ["ff6666", "aaff0a66660a", [[0, 1, 1, 2], [1, 3, 3, 5]]],
                ["equal", [[0, 1, 1, 2], [1, 3, 3, 5]]]
            ],
            [214, "span_budget", [[3, 2], [1, 1, 1], 8], [1, 6, 2]],
            [
                215,
                "span_prefix",
                ["00ff", "0d0a", "00ff0d0a"],
                ["exact", 2, 4]
            ],
            [
                216,
                "span_refusal",
                ["00ff", [1, 1], "00ffbb"],
                ["quarantine", 2, 2, 2]
            ],
            [
                217,
                "span_torn",
                ["00", "110a22ff0a", [2, 3], "00110a22"],
                ["torn", 3, 1, 4]
            ],
            [
                218,
                "span_alias",
                [42, [[2, 1, 3], [3, 1, 3], [5, 6, 7]], 42, [5, 3, 2, 5]],
                [42, [[6, 7], [1, 3]], [0, 1, 1, 0]]
            ],
            [
                219,
                "span_reconcile",
                ["ff", "00", "ff0000", null],
                ["ambiguous", false]
            ],
            [
                220,
                "span_diff",
                ["010203", [2, 1], "0102ff"],
                ["changed", 2, 1]
            ]
        ])
    }

    #[test]
    fn ranked_vectors_and_graph_contracts() {
        let mut a = fresh();
        for v in cases().as_array().unwrap() {
            let op = v[1].as_str().unwrap();
            assert_eq!(run(&mut a, op, v[2].clone()), v[3]);
            let edge = all(&mut a, json!(["show", 1180 + v[0].as_u64().unwrap() - 211]));
            assert_eq!(edge[1]["args"][1], op);
            assert_eq!(edge[1]["retry"], false);
            println!("{v}");
        }
    }

    #[test]
    fn partial_or_duplicated_batches_never_authorize_retries() {
        let mut a = fresh();
        for (actual, reply, answer) in [
            ("55", Value::Null, "missing"),
            ("55aa", Value::Null, "already_present"),
            ("55aa", json!("committed"), "already_present"),
            ("55", json!("committed"), "ambiguous"),
            ("55aa", json!("refused"), "ambiguous"),
            ("55aaaa", json!("committed"), "ambiguous"),
            ("65aa", Value::Null, "ambiguous"),
        ] {
            assert_eq!(
                run(&mut a, "span_reconcile", json!(["55", "aa", actual, reply])),
                json!([answer, false])
            );
        }
        assert_eq!(
            run(&mut a, "span_refusal", json!(["0011", [2], "00ff"])),
            json!(["quarantine", 0, 0, 1])
        );
        assert_eq!(
            run(&mut a, "span_prefix", json!(["0001", "fa", "0002fa"])),
            json!(["changed", 1])
        );
    }

    #[test]
    fn all_byte_cuts_and_mutations_have_an_owner() {
        let mut a = fresh();
        let bytes = b"\x02\0\xff\r\n\x02ff\n";
        let wire = hex::encode(bytes);
        for i in 0..=bytes.len() {
            let partial = hex::encode(&bytes[..i]);
            let answer = run(
                &mut a,
                "span_torn",
                json!(["cafe", wire, [5, 4], format!("cafe{partial}")]),
            );
            let kept = if i == 9 {
                9
            } else if i >= 5 {
                5
            } else {
                0
            };
            assert_eq!(answer[1], kept + 2);
            assert_eq!(answer[2], i - kept);
            assert_eq!(answer[0], if i == 9 { "complete" } else { "torn" });
            if i == 9 {
                continue;
            }
            let mut changed = *bytes;
            changed[i] ^= 1;
            let next = hex::encode(changed);
            assert_eq!(
                run(&mut a, "span_diff", json!([wire, [5, 4], next])),
                json!(["changed", i, usize::from(i >= 5)])
            );
            assert_eq!(
                run(&mut a, "span_torn", json!(["", wire, [5, 4], next])),
                json!(["quarantine", kept, 9 - kept, i])
            );
        }
        let mut a = fresh();
        for budget in 0..=14 {
            let v = run(&mut a, "span_budget", json!([[5, 4], [1, 1, 1], budget]));
            assert_eq!(
                v,
                if budget < 8 {
                    json!([0, 0, 9])
                } else if budget < 13 {
                    json!([1, 8, 4])
                } else {
                    json!([2, 13, 0])
                }
            );
        }
    }

    #[test]
    fn strict_extent_and_identity_boundaries() {
        let mut a = fresh();
        for (op, input) in [
            ("span_split", json!(["Ff", [1]])),
            ("span_split", json!(["aa01", [1]])),
            ("span_split", json!(["a", [1]])),
            ("span_split", json!(["ff".repeat(4097), [4097]])),
            ("span_stop", json!([3, [[0, 2, 2], [1, 3, 3]]])),
            ("span_stop", json!([3, [[0, 1, 1], [2, 3, 3]]])),
            ("span_stop", json!([3, [[0, 1, 0], [2, 3, 4]]])),
            (
                "span_map",
                json!(["ffee", "eeff", [[0, 1, 1, 2], [1, 2, 0, 1]]]),
            ),
            ("span_alias", json!([1, [[7, 0, 1], [7, 3, 4]], 1, [7]])),
            ("span_reconcile", json!(["", "", "", null])),
        ] {
            assert_eq!(invoke(&mut a, op, input)["fault"], "shape", "{op}");
        }
        for (pin, key) in [(1, 8), (2, 7)] {
            assert_eq!(
                run(&mut a, "span_alias", json!([1, [[7, 0, 1]], pin, [key]])),
                json!(["hold"])
            );
        }
        assert_eq!(
            run(
                &mut a,
                "span_map",
                json!(["0d0a00ff6666", "000d0a00fe6666", [[0, 6, 1, 7]]])
            ),
            json!(["changed", 0, 3, 4])
        );
        assert_eq!(
            run(&mut a, "span_split", json!(["00".repeat(4096), [4096]])),
            json!([[0, 4096]])
        );
    }
}
