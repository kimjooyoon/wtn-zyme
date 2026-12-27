mod payouts {
    use super::*;
    include!("fence.rs");
    include!("reconcile.rs");
    use sha2::{Digest, Sha256};
    use wtn_zyme::recovery::Review;

    fn sample() -> (Value, Value, Value, Value) {
        let host = json!(["c".repeat(64), "mina"]);
        let rows = [
            "offer z mina 21 ted",
            "# skipped",
            "offer a mina 21 ann",
            "offer b mina 19 ted",
        ];
        let key = hex::encode(Sha256::digest(format!(
            "wtn quote v2\n0\n{}",
            rows.join("\n")
        )));
        let input = json!(["buy",{"payer":"mina","offers":rows,"cost":61,"quote_id":key,
            "refused":null,"shortfall":0,"spend":{"free":0,"earned":61}}]);
        let ticket = Review::compile(&host, &input).unwrap().ticket();
        let page = json!({"revision":"b".repeat(64),
          "columns":["gross","fee","net","free","earned","day"],"day":12,
          "purchase":{"payment":"paid","quote_id":key,"v":1,"orders":3,"content":"unchecked",
            "funding":"unverified","submission":"unproven","retry_payment":false},
          "rows":[[21,2,19,0,19,11],[19,1,18,0,18,12]],"positions":[0,0,1]});
        (host, input, ticket, page)
    }

    fn evidence(h: &Value, input: &Value, t: &Value, page: &Value) -> Value {
        let compile = || Review::compile(h, input).unwrap();
        let read = compile()
            .resume(t, &json!(["buy", "before_append", null]))
            .unwrap();
        compile()
            .witness(t, &read, page["revision"].as_str().unwrap(), page)
            .unwrap()
    }
    fn query(a: &mut Agent, op: &str, params: &Value) -> Value {
        let result =
            a.tool(&json!({"call":"task","args":["run",op,params],"tokens":2048,"remaining":4096}));
        assert!(result["data"].is_array(), "{result}");
        result
    }

    #[test]
    fn a_single_checked_view_answers_totals_or_paged_order_requests() {
        let (h, q, t, p) = sample();
        let key = evidence(&h, &q, &t, &p);
        let input = json!([h, q, t, key, p]);
        let mut a = fresh();
        let r = query(&mut a, "receipt_join", &input);
        assert_eq!(r["data"], json!([[p["revision"], 3, 2]]));
        let view = query(&mut a, "receipt_status", &input);
        let report = &view["data"][0];
        assert_eq!(report["reported"], "paid");
        assert_eq!(report["sum"], json!([61, 5, 56, 0, 56]));
        for key in ["authority", "retry", "dispatch"] {
            assert_eq!(report[key], false);
        }
        assert_eq!(report["content"], "unchecked");
        let out=a.tool(&json!({"call":"task","args":["run","receipt_rows",input],"tokens":384,"take":1,"remaining":4096}));
        assert_eq!(out["data"], view["data"]);
        assert_eq!(out["n"], 4);
        let follow = a.tool(&json!({"get":out["ref"],"from":1,"tokens":512,"remaining":4096}));
        assert_eq!(
            follow["data"],
            json!([
                ["z", p["rows"][0]],
                ["a", p["rows"][0]],
                ["b", p["rows"][1]]
            ])
        );
        let edges = a.tool(
            &json!({"call":"task","args":["edges",out["ref"]],"tokens":4096,"remaining":8192,"take":64}),
        );
        assert!(
            edges["data"]
                .as_array()
                .unwrap()
                .contains(&json!(["reuse", 0, r["ref"], 0]))
        );
        let mut partial = p.clone();
        partial["positions"][1] = "offered".into();
        partial["purchase"]["payment"] = "not_paid".into();
        let pin = evidence(&h, &q, &t, &partial);
        let held = query(&mut a, "receipt_status", &json!([h, q, t, key, partial]));
        assert_eq!(held["data"][0]["reported"], "unknown");
        let result = query(&mut a, "receipt_status", &json!([h, q, t, pin, partial]));
        assert_eq!(result["data"][0]["reported"], "not_paid");
        assert_eq!(result["data"][0]["sum"], json!([40, 3, 37, 0, 37]));
    }

    #[test]
    fn malformed_and_unnamed_payouts_cannot_pass_even_with_a_matching_source_stamp() {
        let (h, q, t, p) = sample();
        let mut a = fresh();
        for (path, change) in [
            ("/positions", json!([0, 1])),
            ("/positions", json!([0, 1, 1])),
            ("/positions", json!([1, 1, 0])),
            ("/positions", json!([0, null, 1])),
            ("/positions", json!([0, "paid", 1])),
            ("/positions", json!([0, 0, 2])),
            ("/positions", json!([0, "open", 1])),
            ("/positions", json!([0, [0, 1], 1])),
            ("/rows/0", json!([21, 1, 20, 0, 20, 11])),
            ("/rows/1/5", json!(13)),
            ("/rows/0/2", json!(u64::MAX)),
            ("/rows/0/3", json!(u64::MAX)),
            ("/rows/0/4", json!(20)),
            ("/rows/0/0", json!(1)),
            (
                "/rows",
                json!([
                    [21, 2, 19, 0, 19, 11],
                    [19, 1, 18, 0, 18, 12],
                    [22, 2, 20, 0, 20, 12]
                ]),
            ),
            ("/columns/0", json!("net")),
            ("/purchase/payment", json!("not_paid")),
            ("/purchase/submission", json!("proven")),
            ("/purchase/funding", json!("yes")),
            ("/purchase/quote_id", json!("a".repeat(64))),
            ("/purchase/orders", json!(2)),
            ("/purchase/retry_payment", json!(true)),
            ("/purchase/v", json!(2)),
            ("/purchase/content", json!("consumed")),
            ("/revision", json!("d".repeat(64))),
        ] {
            let mut bad = p.clone();
            *bad.pointer_mut(path).unwrap() = change;
            let key = evidence(&h, &q, &t, if path == "/revision" { &p } else { &bad });
            let r = query(&mut a, "receipt_rows", &json!([h, q, t, key, bad]));
            assert_eq!(r["n"], 1, "{path}");
            assert_eq!(r["data"][0]["reported"], "unknown", "{path}");
        }
        for k in ["next_cursor", "revision2", "error", "reason"] {
            let mut bad = p.clone();
            bad[k] = Value::Null;
            let pin = evidence(&h, &q, &t, &bad);
            let r = query(&mut a, "receipt_join", &json!([h, q, t, pin, bad]));
            assert_eq!(r["data"], json!([null]));
        }
    }

    #[test]
    fn witness_needs_the_exact_dispatched_query_revision_and_host_review() {
        let (h, q, t, p) = sample();
        let compile = || Review::compile(&h, &q).unwrap();
        let mut request = compile()
            .resume(&t, &json!(["buy", "after_commit", null]))
            .unwrap();
        let r = compile();
        assert!(r.witness(&t, &request, &"0".repeat(64), &p).is_none());
        request["arguments"]["ids"]
            .as_array_mut()
            .unwrap()
            .reverse();
        assert!(
            r.witness(&t, &request, p["revision"].as_str().unwrap(), &p)
                .is_none()
        );
        let mut changed = q.clone();
        changed[1]["offers"][0] = "offer z mina 21 ron".into();
        assert!(Review::compile(&h, &changed).is_none());
        let mut other = h.clone();
        other[0] = "d".repeat(64).into();
        let pin = evidence(&h, &q, &t, &p);
        let foreign = query(
            &mut fresh(),
            "receipt_status",
            &json!([other, q, t, pin, p]),
        );
        assert_eq!(foreign["data"][0]["reported"], "unknown");
    }
}
