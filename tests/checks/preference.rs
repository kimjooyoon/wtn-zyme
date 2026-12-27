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
}
