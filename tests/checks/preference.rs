mod preference {
    use super::*;

    fn trial(a: &mut Agent, session: bool, base: u64, time: [u64; 2], peak: u64) -> Value {
        let rev = "3a".repeat(32);
        let draft = drive(
            a,
            json!([64, 90, rev, [7, 2, 0, 9, 50, 40, 3], 50, [[8, 8, 1]]]),
        );
        let grant = &draft[3][2];
        let tag = &draft[2][3];
        let request = json!([64, if session { 95 } else { 91 }, draft, tag, grant]);
        let mut windows = Vec::new();
        let mut left = Vec::new();
        let mut right = Vec::new();
        for (j, t) in time.into_iter().enumerate() {
            let dt = base + j as u64;
            let mut l = vec![vec![10, dt - 20, 10]; 20];
            l.extend(vec![vec![100, 90, 70]; 5]);
            let mut r = vec![vec![11, t - 11]; 20];
            r.extend(vec![if session { vec![peak] } else { vec![peak, 64] }; 5]);
            windows.push(json!([
                [vec![dt; 20], vec![100; 5]],
                [vec![t; 20], vec![peak; 5]]
            ]));
            left.push(l);
            right.push(r);
        }
        let parts = if session {
            json!([96, left, right, [259, 7, 7, 0, 9, 0, 0, 50, 40, 3]])
        } else {
            json!([90, left, right])
        };
        let out = json!([[52, "13".repeat(32)], [200, "14".repeat(32)]]);
        let exe = json!([[100, "11".repeat(32)], [97, "12".repeat(32)]]);
        let q = json!([
            67,
            4,
            [request, grant, tag, exe, [40, rev], [out, out], parts],
            windows
        ]);
        let response = drive(a, q.clone());
        json!([q, response])
    }

    #[test]
    fn comparison_replays_every_window_and_crosses_both_references() {
        let mut a = Agent::open(None).unwrap();
        for id in [735, 736] {
            let page =
                a.tool(&json!({"call":"find","args":["show",id],"remaining":8192,"tokens":384}));
            assert_eq!(page["data"][0][0], id);
            assert_eq!(page["data"][1]["dispatch"], false, "{page}");
            assert_eq!(page["data"][1]["retry"], false);
        }
        for (base, time, peak, picks) in [
            (900, [873, 873], 92, [0, 717, 727, 727]),
            (900, [873, 874], 92, [0, 717, 727, 717]),
            (900, [800, 800], 93, [0, 717, 727, 717]),
            (980, [900, 900], 90, [0, 0, 727, 727]),
            (980, [1080, 1080], 90, [0, 0, 0, 0]),
            (900, [800, 1080], 90, [0, 717, 0, 717]),
        ] {
            let split = trial(&mut a, false, 1000, [base; 2], 90);
            let held = trial(&mut a, true, 1200, time, peak);
            assert_eq!(held[1][2], 1);
            let pair = json!([split, held]);
            let mut seals = std::collections::BTreeSet::new();
            for (mask, pick) in picks.into_iter().enumerate() {
                let result = drive(&mut a, json!([67, 5, mask, pair]));
                assert_eq!(result[2], pick, "{result}");
                assert_eq!(result[3], mask);
                assert_eq!(result[7], false);
                assert!(seals.insert(result[6].to_string()));
            }
        }
    }

    #[test]
    fn mixed_workload_and_forged_outcomes_do_not_recommend_a_path() {
        let mut a = Agent::open(None).unwrap();
        let split = trial(&mut a, false, 1000, [900; 2], 90);
        let held = trial(&mut a, true, 1100, [800; 2], 91);
        let pair = json!([split, held]);
        let result = drive(&mut a, json!([67, 5, 3, pair]));
        let task = drive(&mut a, json!([63, ["run", "claim_prefer", [3, pair]]]));
        assert_eq!(task[1]["data"], json!([result]), "{task}");
        for mask in [json!(4), Value::Null, json!(-1)] {
            assert!(a.request(&json!([67, 5, mask, pair])).is_err());
        }
        let mut edited = held.clone();
        edited[1][2] = json!(0);
        let mut mismatched = held.clone();
        mismatched[0][2][3][0][1] = json!("ff".repeat(32));
        mismatched[1] = drive(&mut a, mismatched[0].clone());
        let mut reply = held.clone();
        for i in 0..2 {
            reply[0][2][5][i][1][1] = json!("21".repeat(32));
        }
        reply[1] = drive(&mut a, reply[0].clone());
        for other in [edited, mismatched, reply, split.clone()] {
            assert!(a.request(&json!([67, 5, 3, [split, other]])).is_err());
        }
        assert!(a.request(&json!([67, 5, 3, [held, split]])).is_err());
    }

    fn bundle() -> Value {
        let mut a = Agent::open(None).unwrap();
        let mut pair = [
            trial(&mut a, false, 1000, [908, 1010], 90),
            trial(&mut a, true, 1200, [800, 800], 92),
        ];
        for observation in &mut pair {
            let q = &mut observation[0];
            for window in 0..2 {
                for side in 0..2 {
                    for peak in q[3][window][side][1].as_array_mut().unwrap() {
                        *peak = json!(peak.as_u64().unwrap() * 4096)
                    }
                    for record in &mut q[2][6][1 + side][window].as_array_mut().unwrap()[20..] {
                        for peak in record.as_array_mut().unwrap() {
                            *peak = json!(peak.as_u64().unwrap() * 4096)
                        }
                    }
                }
            }
            observation[1] = drive(&mut a, q.clone());
        }
        let output = &pair[0][0][2][5][0];
        let cases: Vec<_> = (0..4)
            .map(|m| json!([drive(&mut a, json!([67, 5, m, pair])), output]))
            .collect();
        json!([
            741,
            1,
            ["d".repeat(40), 198, 2],
            [123, format!("sha256:{}", "c".repeat(64)), "z5-z0-2"],
            [
                1,
                "aarch64-unknown-linux-gnu",
                "test",
                "v1",
                "rust",
                64,
                4096
            ],
            "e".repeat(40),
            pair,
            cases
        ])
    }

    fn encode(value: &Value) -> (Vec<u8>, String) {
        use sha2::{Digest, Sha256};
        let bytes = format!("{value}\n").into_bytes();
        let hash = hex::encode(Sha256::digest(&bytes));
        (bytes, hash)
    }

    fn task(a: &mut Agent, args: Value) -> Value {
        a.tool(&json!({"call":"task","args":args,"remaining":8192,"tokens":384}))
    }

    #[test]
    fn mounted_claims_match_full_replay_and_have_queryable_failures() {
        let mut a = Agent::open(None).unwrap();
        let doc = bundle();
        let (bytes, sha) = encode(&doc);
        let info = json!({"call":"find","args":["show",741],"remaining":8192});
        assert_eq!(a.tool(&info)["data"][0][2], "needs_profile");
        assert_eq!(task(&mut a, json!(["claim", 3]))["fault"], "dependency");
        a.bind_claim_profile(&bytes, &sha).unwrap();
        assert!(a.bind_claim_profile(&bytes, &sha).is_err());
        assert_eq!(a.tool(&info)["data"][0][2], "available");
        assert_eq!(
            task(&mut a, json!(["claim"]))["data"][0],
            json!([741, 1, sha, doc[2], doc[5], false])
        );
        for i in 0..24 {
            let mask = i % 4;
            let r = task(&mut a, json!(["claim", mask, sha]));
            assert_eq!(r["data"], json!([doc[7][mask][0]]));
            assert_eq!(r["data"][0][2], [0, 0, 727, 727][mask]);
            let edges = task(&mut a, json!(["edges", r["ref"]]));
            assert_eq!(edges["data"][1], json!(["profile", 741, sha, [mask]]));
        }
        for (k, target) in [717, 727].into_iter().enumerate() {
            for p in 0..2 {
                for r in 0..=1 + k {
                    let reference = if r == 2 { 717 } else { r };
                    let row = task(&mut a, json!(["claim", target, p, reference, sha]));
                    let base = if r == 2 {
                        &doc[6][0][1][5][p][1]
                    } else {
                        &doc[6][r][1][5][p][0]
                    };
                    let actual = &doc[6][k][1][5][p][1];
                    let bits = if k == 0 && p == 1 && r == 0 { 1 } else { 0 };
                    assert_eq!(
                        row["data"],
                        json!([[
                            742,
                            target,
                            p,
                            reference,
                            base,
                            actual,
                            [97, 103, 103, if r == 2 { 100 } else { 97 }],
                            bits,
                            false
                        ]])
                    );
                }
            }
        }
        for q in [
            json!(["claim", 4]),
            json!(["claim", -1]),
            json!(["claim", 1, "f".repeat(64)]),
            json!(["claim", 727, 2, 1]),
            json!(["claim", 717, 0, 717]),
            json!(["claim", 727, 1, 1, "a".repeat(64)]),
            json!(["claim", 0, doc]),
            json!(["claim", 727, 0, 2]),
        ] {
            assert!(task(&mut a, q).get("fault").is_some());
        }
        assert_eq!(task(&mut a, json!(["claim", 3]))["data"][0], doc[7][3][0]);
    }

    #[test]
    fn mounted_profile_is_checked_before_it_is_published() {
        let original = bundle();
        let (raw, hash) = encode(&original);
        let mut a = Agent::open(None).unwrap();
        assert!(
            Agent::certified()
                .unwrap()
                .bind_claim_profile(&raw, &hash)
                .is_err()
        );
        assert!(a.bind_claim_profile(&raw, &"0".repeat(64)).is_err());
        for (ptr, edit) in [
            ("/1", json!(2)),
            ("/2/0", json!("bad")),
            ("/2/2", json!(3)),
            ("/3", Value::Null),
            ("/3/0", json!(0)),
            ("/3/1", json!("sha256:")),
            ("/3/2", json!("z5-z2-2")),
            ("/4/1", json!("unknown")),
            ("/4/2", json!("\n")),
            ("/4/6", json!(65536)),
            ("/5", json!("d")),
            ("/6/0/0/3/0/1/0/0", json!(7)),
            ("/6/0/1/2", json!(1)),
            ("/7/0/0/2", json!(727)),
            ("/7/2/1/0/0", json!(45)),
            ("/7/1/0/7", json!(true)),
        ] {
            let mut forged = original.clone();
            *forged.pointer_mut(ptr).unwrap() = edit;
            let (bytes, digest) = encode(&forged);
            assert!(a.bind_claim_profile(&bytes, &digest).is_err(), "{ptr}");
        }
        assert_eq!(task(&mut a, json!(["claim"]))["fault"], "dependency");
        a.bind_claim_profile(&raw, &hash).unwrap();
        assert_eq!(
            task(&mut a, json!(["claim", 0]))["data"][0],
            original[7][0][0]
        );
    }
}
