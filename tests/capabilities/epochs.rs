mod epochs {
    use super::*;
    use wtn_zyme::Epochs;

    #[test]
    fn discovered_program_and_native_plan_share_the_exact_reply_ceiling() {
        let mut a = fresh();
        let info = all(&mut a, json!(["show", "epoch_batch"]));
        assert_eq!(info[0][0], 1455);
        let contract = all(&mut a, json!(["show", info[1]["costs"]]));
        assert_eq!(contract[1]["pairs"], 31);
        let q = &info[2]["example"];
        let v = a.request(q).unwrap();
        assert_eq!(v[2][0], json!(["wait", 8]));
        assert_eq!(v[2][1][0], "ready");
        assert_eq!(v[2][1][1][0], 8);
        assert_eq!(v[3], false);
        let task=a.tool(&json!({"call":"task","args":["run",info[2]["task"],[q[2],q[3],q[4]]],"tokens":768,"remaining":4096}));
        assert_eq!(task["data"], json!([v]));
        let n = serde_json::to_vec(&v).unwrap().len();
        let roots = Epochs::open(&q[2]).unwrap();
        assert_eq!(roots.run(&q[3], &json!(n)).unwrap(), v);
        for limit in [0, n - 1, 65537] {
            assert!(roots.run(&q[3], &json!(limit)).is_err());
        }
    }

    #[test]
    fn ten_operations_preserve_pins_and_reject_partial_or_substituted_results() {
        let old = json!([7, 11, [[4, 1, 0, 7], [8, 2, 1, 9]]]);
        let new = json!([7, 12, [[2, 1, 0, 3], [4, 1, 0, 14]]]);
        let host = json!([7, 2, 3, 1]);
        let dest = json!([7, 9, 5, 2]);
        let readers = json!([host]);
        let bank = Epochs::open(&json!([new, old])).unwrap();
        let scalar = |op, args: &[&Value]| Epochs::single(op, args).unwrap();
        let h = scalar(960, &[&old, &readers])[1][0].take();
        let next = scalar(960, &[&new, &readers])[1][0].take();
        let cursor = scalar(962, &[&old, &host, &h, &Value::Null, &json!(1)])[2].take();
        let outgoing = json!([[host, h, cursor]]);
        let calls = json!([
            [960, 11, readers],
            [961, 11, host, h, [8, 9, 8, 4]],
            [962, 11, host, h, cursor, 1],
            [963, 11, host, h, [3, 8], 32],
            [964, 11, host, h, [0, null], ["group", "value"]],
            [965, host, [7, 12], [11]],
            [966, host, [11, h], [12, next], [2, 4, 8]],
            [967, 12, dest, h, cursor],
            [968, 11, host, h, [1, 2], [0, 1]],
            [969, [11, 12], outgoing, [dest]]
        ]);
        let result = bank.run(&calls, &json!(4096)).unwrap();
        let reference = json!([
            scalar(960, &[&old, &readers]),
            scalar(961, &[&old, &host, &h, &json!([8, 9, 8, 4])]),
            scalar(962, &[&old, &host, &h, &cursor, &json!(1)]),
            scalar(963, &[&old, &host, &h, &json!([3, 8]), &json!(32)]),
            scalar(
                964,
                &[
                    &old,
                    &host,
                    &h,
                    &json!([0, null]),
                    &json!(["group", "value"])
                ]
            ),
            scalar(965, &[&host, &json!([7, 12]), &json!([old])]),
            scalar(
                966,
                &[
                    &host,
                    &json!([old, h]),
                    &json!([new, next]),
                    &json!([2, 4, 8])
                ]
            ),
            scalar(967, &[&new, &dest, &h, &cursor]),
            scalar(968, &[&old, &host, &h, &json!([1, 2]), &json!([0, 1])]),
            scalar(969, &[&json!([old, new]), &outgoing, &json!([dest])])
        ]);
        assert_eq!(result[2], reference);
        assert_eq!(result[2][6]["removed"], json!([8]));
        assert_eq!(result[2][7][0], "restart");
        for (at, path, v) in [
            (0, "/0/0", json!(959)),
            (1, "/1/1", json!(12)),
            (1, "/1/2/3", json!(2)),
            (2, "/2/4/0", json!(2)),
            (3, "/3/3", next.clone()),
            (4, "/4/2", dest.clone()),
            (5, "/5/3", json!([11, 11])),
            (5, "/5/3", json!([13])),
            (6, "/6/3/1", h.clone()),
            (7, "/7/1", json!(0)),
            (8, "/8/5", json!([0, 0])),
            (9, "/9/1", json!([12])),
            (9, "/9/3", json!([host])),
        ] {
            let mut altered = calls.clone();
            *altered.pointer_mut(path).unwrap() = v;
            assert_eq!(bank.run(&altered, &json!(4096)), Err((27, at)));
        }
        for images in [
            json!([]),
            json!([old, old]),
            json!([old, [8, 12, []]]),
            json!([old, [7, 11, []]]),
            json!([(1..=17).map(|n| json!([7, n, []])).collect::<Vec<_>>()]),
        ] {
            assert!(Epochs::open(&images).is_err())
        }
        assert_eq!(
            bank.run(&json!(vec![calls[0].clone(); 257]), &json!(65536)),
            Err((27, 3))
        );
        assert_eq!(bank.run(&calls, &json!(4096)).unwrap(), result);
    }
}
