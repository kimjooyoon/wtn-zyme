use super::*;

fn compare(rows: &Value) {
    let old = json!("c1".repeat(32));
    let pin = json!("7f".repeat(32));
    for earlier in [batch::compile, runs::compile] {
        let src = earlier(&old, rows, &json!(17)).unwrap();
        let original = src.clone();
        for (rev, n) in [(&pin, 1), (&old, 1048576), (&pin, 4197), (&old, 17)] {
            let result = compile(&src, rev, &json!(n)).unwrap();
            let baseline = runs::compile(rev, rows, &json!(n)).unwrap();
            assert_eq!(result, baseline, "{rows}");
            assert_eq!(compile(&result, rev, &json!(n)).unwrap(), result);
            assert_eq!(result[6], false);
            if *rev != old || n != 17 {
                assert_ne!(src[4], result[4]);
            }
        }
        assert_eq!(src, original);
    }
}

#[test]
fn reprice_and_canonicalize_without_losing_order_or_multiplicity() {
    for rows in [
        json!([[65535, 1]]),
        json!([[0, 32768, 1, 1024]]),
        json!([[65535, 1, -1, 1024]]),
        json!([[30, 4, -5, 5], [35, 4], [35, 4]]),
        json!([[5, 1, 0, 1024]]),
        json!([[2, 1, 32766, 3]]),
        json!([[0, 1], [65535, 1]]),
        json!([[32768, 32768, 0, 327], [65, 3, 2, 59], [54, 4, 1, 13]]),
    ] {
        compare(&rows)
    }
    for n in [1, 2, 3, 8, 9, 127, 128, 255, 256, 512, 1023, 1024] {
        let rows = (0..n)
            .map(|k| json!([(k * 7919) % 48000, 1 + k % 28]))
            .collect::<Vec<_>>();
        compare(&json!(rows));
    }
    for k in 0..64 {
        let w = 1 + 7 * k;
        let n = 3 + k % 14;
        compare(&json!([
            [k, w, 1, n],
            [k + 13, w, 0, n],
            [60000, w, -503, n],
            [65535, 1]
        ]));
    }
}

#[test]
fn alternate_valid_layouts_match_a_full_compilation() {
    let old = json!("01".repeat(32));
    let rev = json!("13".repeat(32));
    for spec in [
        json!([9, 31, 0, 1]),
        json!([9, 31, -9, 2]),
        json!([0, 16, 1, 1024]),
        json!([4, 1, 4, 9]),
    ] {
        let src = sweep::compile(&old, &spec, &json!(11)).unwrap();
        let rows = json!([spec]);
        let fresh = runs::compile(&rev, &rows, &json!(501)).unwrap();
        assert_eq!(compile(&src, &rev, &json!(501)).unwrap(), fresh);
        let mut frame = vec![127, 1];
        frame.extend([1; 32]);
        frame.extend(11u32.to_le_bytes());
        batch::expand(&mut frame, &spec, 0).unwrap();
        let other = Batch::parse(&frame).unwrap();
        let quote =
            |v: &[u8], tag| runs::quote(v, tag, other.rows(), other.bounds(), other.cost(), 11);
        let raw = quote(&frame, batch::seal(&frame));
        assert_eq!(compile(&raw, &rev, &json!(501)).unwrap(), fresh);
        if let Some(packed) = runs::pack(&frame) {
            let alt = quote(&packed, runs::seal(&packed));
            assert_eq!(compile(&alt, &rev, &json!(501)).unwrap(), fresh);
        }
    }
}

#[test]
fn reject_partial_or_inconsistent_receipts_before_resealing() {
    let pin = json!("a0".repeat(32));
    for rows in [
        json!([[2, 8], [5, 6]]),
        json!([[8, 64, 1, 63]]),
        json!([[9, 3, 0, 7], [4, 2]]),
    ] {
        let original = runs::compile(&pin, &rows, &json!(1000)).unwrap();
        for (ptr, value) in [
            ("/0", json!(99)),
            ("/1", json!(139)),
            ("/2/0", json!(0)),
            ("/2/1/0", json!(7)),
            ("/2/2/0", json!(999999)),
            ("/2/3", json!(1001)),
            ("/3", json!(1)),
            ("/4", json!("aa".repeat(32))),
            ("/5", Value::Null),
            ("/6", json!(true)),
        ] {
            let mut v = original.clone();
            *v.pointer_mut(ptr).unwrap() = value;
            assert_ne!(original, v);
            assert!(compile(&v, &pin, &json!(1)).is_err(), "{ptr}")
        }
        for bad in [json!(0), json!(1048577), json!(-1), json!(0.5)] {
            assert!(compile(&original, &pin, &bad).is_err());
        }
        for bad in [json!("FF".repeat(32)), json!("a".repeat(63)), json!(1)] {
            assert!(compile(&original, &bad, &json!(1)).is_err());
        }
        let mut bad = original.clone();
        let mut payload = hex::decode(original[5].as_str().unwrap()).unwrap();
        payload[2] ^= 1;
        bad[5] = json!(hex::encode(payload));
        assert!(compile(&bad, &pin, &json!(1)).is_err())
    }
}
