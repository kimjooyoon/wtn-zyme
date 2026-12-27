mod settle {
    use super::covplan::{invoke, reject, vector};
    use super::*;

    #[test]
    fn settlement_examples() {
        let rows = json!([[1, 10, 60], [2, 0, 21]]);
        vector(
            121,
            "split_check",
            json!([[[1, 70, 10, 60], [2, 20, 0, 21]]]),
            json!({"balanced":[[1,10,60]],"requote":[2]}),
        );
        vector(
            122,
            "fee_schedule",
            json!([rows]),
            json!([[[1, 4], [2, 2]], 6]),
        );
        vector(
            123,
            "fee_waterfall",
            json!([rows, [[1, 4], [2, 2]]]),
            json!({"rows":[[1,6,60],[2,0,19]],"totals":[76,6,79,6]}),
        );
        vector(
            124,
            "earned_floor",
            json!([rows, [1, 0]]),
            json!([76, 0, 76, 5]),
        );
        let orders = json!([[1, 3, 4, 8, 0], [2, 3, 5, 3, 0], [3, 6, 9, 7, 1]]);
        vector(
            125,
            "debit_orders",
            json!([orders, [[1, 2], [1, 3, 2]]]),
            json!({"debits":[[3,11]],"held":[]}),
        );
        vector(
            126,
            "debit_guard",
            json!([[[3, 11]], [[3, 20, 4, 3]]]),
            json!([[3, 2, 0]]),
        );
        vector(
            127,
            "seller_reprice",
            json!([orders, [4]]),
            json!({"priced":[[1,8]],"reuse":[3],"held":[2]}),
        );
        vector(
            128,
            "settle_limit",
            json!([rows, [70, 1], 3]),
            json!([2, 0]),
        );
        let terms = json!([[1, 3, "s", "a", 10, 60, 8], [2, 3, "s", "b", 0, 21, 3]]);
        vector(
            129,
            "review_changes",
            json!([[7, terms, [[3, 17, 2, 1]]], [7, terms, [[3, 16, 2, 1]]]]),
            json!(["requote", "funding"]),
        );
        vector(
            130,
            "pack_quote",
            json!([terms]),
            json!([
                ["s", "a", "b"],
                [[1, 3, 0, 1, 10, 60, 8], [2, 3, 0, 2, 0, 21, 3]]
            ]),
        );
    }

    #[test]
    fn fee_rounding_is_per_order_and_free_absorbs_first() {
        let rows = json!([[1, 0, 19], [2, 1, 19], [3, 3, 18]]);
        let schedule = invoke("fee_schedule", json!([rows]));
        assert_eq!(schedule, json!([[[1, 1], [2, 1], [3, 2]], 4]));
        assert_ne!(schedule[1], 3);
        let split = invoke("fee_waterfall", json!([rows, schedule[0]]));
        assert_eq!(split["rows"], json!([[1, 0, 18], [2, 0, 19], [3, 1, 18]]));
        reject("fee_waterfall", json!([rows, [[1, 1], [2, 1], [3, 1]]]));
        reject("fee_schedule", json!([[[1, 0, 0]]]));
        reject("split_check", json!([[[1, 4, 2, 2], [1, 4, 1, 3]]]));
        for gross in [19u64, 20, 21, 39, 40, 41] {
            let charge = gross.div_ceil(20);
            for free in 0..=charge + 1 {
                let row = json!([[1, free, gross - free]]);
                let old = invoke("earned_floor", json!([row, [0]]));
                let later = invoke("earned_floor", json!([row, [1]]));
                assert_eq!(old[0], later[0]);
                assert_eq!(old[1], free.saturating_sub(charge));
                assert_eq!(later[2], later[0]);
                assert_eq!(old[2], gross - free - charge.saturating_sub(free));
            }
        }
    }

    #[test]
    fn reward_limits_preserve_full_width_sums() {
        let mut rows: Vec<_> = (1..=256).map(|id| [id, 0, 1_000_000_000]).collect();
        let totals = invoke("earned_floor", json!([rows, vec![1; 256]]));
        assert_eq!(
            totals,
            json!([243_200_000_000u64, 0, 243_200_000_000u64, 12_800_000_000u64])
        );
        rows.push([257, 1, 2]);
        reject("earned_floor", json!([rows, vec![1; 257]]));
        reject("fee_schedule", json!([[[1, 1, 1_000_000_000]]]));
        reject("earned_floor", json!([[[1, 0, 20]], []]));
        for (cost, remaining, gap) in [(18, 1, 0), (19, 0, 0), (20, 0, 1)] {
            assert_eq!(
                invoke("settle_limit", json!([[[1, 500, 20]], [cost], 0])),
                json!([remaining, gap])
            );
        }
    }

    #[test]
    fn dependency_references_do_not_create_funds_or_seller_authority() {
        let orders = json!([
            [1, 4, 7, 8, 0],
            [2, 4, 8, 3, 0],
            [3, 5, null, 9, 0],
            [4, null, 8, 2, 1]
        ]);
        let out = invoke("debit_orders", json!([orders, [[1, 1, 4], [1, 2, 3, 9]]]));
        assert_eq!(out, json!({"debits":[[4,11]],"held":[3,9]}));
        let reprice = invoke("seller_reprice", json!([orders, [7]]));
        assert_eq!(reprice, json!({"priced":[[1,8]],"reuse":[4],"held":[2,3]}));
        for (balance, rest, gap) in [(18, 0, 1), (19, 0, 0), (20, 1, 0)] {
            assert_eq!(
                invoke("debit_guard", json!([out["debits"], [[4, balance, 5, 3]]])),
                json!([[4, rest, gap]])
            );
        }
        reject("debit_guard", json!([[[1, 2]], [[2, 0, 0, 0]]]));
        reject("debit_orders", json!([[orders[0], orders[0]], [[1]]]));
        reject("seller_reprice", json!([orders, [7, 7]]));
    }

    #[test]
    fn same_total_does_not_hide_term_review_changes() {
        let q = json!([7, [[1, 4, 7, 5, 6, 14, 8]], [[4, 12, 1, 1]]]);
        assert_eq!(invoke("review_changes", json!([q, q])), json!(["same"]));
        let mut other = q.clone();
        other[1][0][4] = 5.into();
        other[1][0][5] = 15.into();
        assert_eq!(invoke("review_changes", json!([q, other]))[1], "terms");
        other[1][0][3] = Value::Null;
        assert_eq!(
            invoke("review_changes", json!([other, other]))[1],
            "unknown"
        );
        let mut stale = q.clone();
        stale[0] = 8.into();
        assert_eq!(invoke("review_changes", json!([q, stale]))[1], "revision");
        stale[2][0][1] = 9.into();
        assert_eq!(
            invoke("review_changes", json!([stale, stale]))[1],
            "deficit"
        );
    }

    fn terms_at(limit: usize) -> Value {
        let mut keys = vec!["seller".to_string()];
        let mut rows = vec![];
        for i in 1..=160 {
            keys.push(format!("proof{i}"));
            rows.push(json!([i, 1, 0, i, 2, 3, 4]));
        }
        let extra = limit - serde_json::to_vec(&(&keys, &rows)).unwrap().len();
        for (i, key) in keys[1..].iter_mut().enumerate() {
            key.push_str(&"x".repeat(extra / 160 + usize::from(i < extra % 160)));
        }
        Value::Array(
            keys[1..]
                .iter()
                .enumerate()
                .map(|(i, p)| json!([i + 1, 1, "seller", p, 2, 3, 4]))
                .collect(),
        )
    }

    #[test]
    fn packed_terms_roundtrip_at_the_exact_byte_limit() {
        for bytes in [65535, 65536, 65537] {
            let terms = terms_at(bytes);
            let packed = invoke("pack_quote", json!([terms]));
            if bytes > 65536 {
                assert_eq!(packed, json!({"hold":"size","bytes":bytes}));
                continue;
            }
            assert_eq!(serde_json::to_vec(&packed).unwrap().len(), bytes);
            let restore: Vec<_> = packed[1]
                .as_array()
                .unwrap()
                .iter()
                .map(|row| {
                    let mut item = row.clone();
                    for i in 2..=3 {
                        item[i] = packed[0][row[i].as_u64().unwrap() as usize].clone();
                    }
                    item
                })
                .collect();
            assert_eq!(json!(restore), terms);
        }
        reject(
            "pack_quote",
            json!([[[1, 1, "s", "x".repeat(501), 2, 3, 1]]]),
        );
    }
}
