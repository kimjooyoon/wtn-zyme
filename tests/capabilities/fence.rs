mod fence {
    use super::*;

    #[test]
    fn reporting_faults_are_independent_of_the_checked_payment_and_cannot_inject_actions() {
        let (h, q, t, p) = sample();
        let key = evidence(&h, &q, &t, &p);
        for fp in [true, false] {
            let pin = if fp { key.clone() } else { Value::Null };
            let status =
                query(&mut fresh(), "receipt_status", &json!([h, q, t, pin, p]))["data"][0].clone();
            for (faults, expected) in [
                (json!({}), json!([])),
                (
                    json!({"earnings_error":"private"}),
                    json!(["earnings_error"]),
                ),
                (
                    json!({"next_error":{"call":"buy"},"reported":"paid","retry":true}),
                    json!(["next_error"]),
                ),
                (
                    json!({"earnings_error":1,"next_error":true}),
                    json!(["earnings_error", "next_error"]),
                ),
                (json!([]), json!(["invalid"])),
            ] {
                let got = query(
                    &mut fresh(),
                    "receipt_errors",
                    &json!([h, q, t, pin, p, faults]),
                );
                assert_eq!(
                    got["data"][0],
                    json!({"payment":status,"diagnostics":expected,"retry":false,"dispatch":false})
                );
            }
        }
    }

    #[test]
    fn same_review_returns_one_stable_disposition_after_restart() {
        let (h, q, t, p) = sample();
        let key = evidence(&h, &q, &t, &p);
        let run = |anchor: &Value, page: &Value, prior: &Value| {
            query(
                &mut fresh(),
                "receipt_replay",
                &json!([h, q, t, anchor, page, prior]),
            )["data"][0]
                .clone()
        };
        let first = run(&key, &p, &Value::Null);
        assert_eq!(first["reported"], "paid");
        let prior = &first["record"];
        assert_eq!(prior.as_str().unwrap().len(), 64);
        assert_eq!(&run(&key, &p, prior), &first);
        let mut other = p.clone();
        other["revision"] = json!("f".repeat(64));
        let changed = evidence(&h, &q, &t, &other);
        for held in [
            run(&key, &p, &json!("c".repeat(64))),
            run(&changed, &other, prior),
            run(&key, &other, prior),
            run(&changed, &p, &Value::Null),
        ] {
            assert_eq!(
                held,
                json!({"reported":"unknown","record":null,"retry":false,"dispatch":false,"authority":false})
            );
        }
    }

    #[test]
    fn both_replays_must_match_the_committed_image_through_eof() {
        let (h, q, t, _) = sample();
        let input = json!([h, q, t, ["buy", "unknown", null]]);
        let mut agent = fresh();
        let read = query(&mut agent, "recover_read", &input)["data"][0].clone();
        for (images, expected) in [
            (json!(["ff00", "ff00", "ff00"]), Value::Null),
            (json!(["ff00", "ff", "ff00"]), json!([0, 1])),
            (json!(["ff00", "ff00", "ff0000"]), json!([1, 2])),
            (json!(["ff00", "ff01", "0000"]), json!([1, 0])),
            (json!(["ff00", "0100", "0000"]), json!([0, 0])),
            (json!(["ff00", "ff00", "ff0"]), json!("invalid")),
            (json!(["ff00", "ff00"]), json!("invalid")),
            (json!(["ff", "ff", "GG"]), json!("invalid")),
        ] {
            let mut a = input.clone();
            a.as_array_mut().unwrap().push(images);
            let r = query(&mut agent, "replay_fence", &a);
            let mut out = read.clone();
            if !expected.is_null() {
                out["read"] = Value::Null
            }
            out["divergence"] = expected;
            assert_eq!(r["data"][0], out);
        }
        let prefix = vec![15u8; 65536];
        assert_eq!(wtn_zyme::recovery::divergence(&prefix, &prefix), None);
        for i in [0, 1, 255, 65535] {
            let mut modified = prefix.clone();
            modified[i] ^= 1;
            assert_eq!(wtn_zyme::recovery::divergence(&prefix, &modified), Some(i));
            assert_eq!(
                wtn_zyme::recovery::divergence(&prefix[..i], &prefix),
                Some(i)
            );
        }
    }
}
