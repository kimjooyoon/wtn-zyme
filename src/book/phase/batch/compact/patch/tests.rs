use super::*;
use crate::book::phase::batch;

fn patch(q: &Value, edits: &Value) -> Value {
    compile(q, edits, &json!(HEX)).unwrap()
}
fn compare(q: &Value, changes: &Value, expected: &Value) {
    let pin = json!("4a".repeat(32));
    let cap = json!(524288);
    let mut frame = vec![0; HEAD];
    for (i, x) in expected.as_array().unwrap().iter().enumerate() {
        batch::expand(&mut frame, x, i).unwrap();
    }
    let oracle: Vec<u8> = runs::encode(&frame[HEAD..]).collect();
    let out = patch(q, changes);
    assert_eq!(open(&out).unwrap(), oracle);
    assert_eq!(out, patch(expected, &json!([])));
    let receipt = runs::compile(&pin, expected, &cap).unwrap();
    assert_eq!(runs::lower(&pin, &out, &cap).unwrap(), receipt);
    assert_eq!(patch(&receipt, &json!([])), out);
}

#[test]
fn all_cuts_cross_a_run() {
    for (a, d, w) in [
        (0, 1, 1),
        (60000, -6000, 300),
        (32768, 0, 32768),
        (65535, -1, 1),
    ] {
        let q = json!([[a, w, d, 10]]);
        let base: Vec<_> = (0..10).map(|i| [a + i * d, w]).collect();
        for at in 0..=10 {
            for end in at..=10 {
                for add in [
                    vec![],
                    vec![[0, 1]],
                    vec![[0, 1], [65535, 1]],
                    base[at..end].to_vec(),
                ] {
                    if add.is_empty() && (end == at || end - at == 10) {
                        continue;
                    }
                    let expected = [&base[..at], add.as_slice(), &base[end..]].concat();
                    compare(&q, &json!([[at, end - at, add]]), &json!(expected));
                }
            }
        }
    }
}

#[test]
fn multiple_edits_use_base_coordinates() {
    let before = json!([[0, 1, 2, 4], [6, 3, 0, 6], [65535, 1, -65535, 2]]);
    let edits = json!([
        [0, 0, [[9, 1]]],
        [2, 4, [[11, 8, -2, 3]]],
        [6, 2, []],
        [9, 1, [[65535, 1]]],
        [12, 0, [[0, 1]]]
    ]);
    let after = json!([
        [9, 1],
        [0, 1],
        [2, 1],
        [11, 8],
        [9, 8],
        [7, 8],
        [6, 3],
        [65535, 1],
        [65535, 1],
        [0, 1],
        [0, 1]
    ]);
    for q in [
        before.clone(),
        patch(&before, &json!([])),
        runs::compile(&json!("ae".repeat(32)), &before, &json!(1000)).unwrap(),
    ] {
        compare(&q, &edits, &after)
    }
    let mut seed = 33u32;
    let mut byte = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 24) as usize
    };
    for _ in 0..512 {
        let n = byte() % 60 + 3;
        let rows: Vec<_> = (0..n).map(|_| [byte(), 1 + byte() % 3]).collect();
        let split = byte() % (n - 1) + 1;
        let i = byte() % split;
        let j = i + byte() % (1 + split - i);
        let k = split + byte() % (n + 1 - split);
        let z = k + byte() % (1 + n - k);
        let ops = json!([[i, j - i, [[127, 8, 0, 3]]], [k, z - k, [[0, 1, 1, 4]]]]);
        let flat = [
            &rows[..i],
            &[[127, 8]; 3],
            &rows[j..k],
            &[[0, 1], [1, 1], [2, 1], [3, 1]],
            &rows[z..],
        ]
        .concat();
        compare(&json!(rows), &ops, &json!(flat));
    }
}

#[test]
fn bounded_and_untrusted() {
    let q = json!([[4, 1, 0, 1024]]);
    let edits = json!([[14, 100, [[1, 5, 1, 99]]]]);
    let full = patch(&q, &edits);
    assert_eq!(full[2][0], 1023);
    let needed = full[4].as_str().unwrap().len();
    assert_eq!(compile(&q, &edits, &json!(needed)).unwrap(), full);
    let mut quote = full.clone();
    quote[4] = Value::Null;
    for cap in [0, needed - 1] {
        assert_eq!(compile(&q, &edits, &json!(cap)).unwrap(), quote);
    }
    let again = super::super::compile(&full, &json!(14337)).unwrap();
    assert_eq!(again[3], full[3]);
    assert_eq!(again[2][0], OP);
    for (idx, v) in [
        (0, json!(63)),
        (1, json!(133)),
        (2, json!([1024, 4])),
        (3, json!("0".repeat(64))),
        (4, Value::Null),
        (4, json!("2".repeat(HEX + 8))),
        (4, json!("zzzzzzzz")),
        (4, json!("0000000")),
        (5, json!(true)),
    ] {
        let mut bad = full.clone();
        bad[idx] = v;
        assert!(compile(&bad, &json!([]), &json!(0)).is_err(), "{idx}");
        assert!(runs::lower(&json!("33".repeat(32)), &bad, &json!(1)).is_err());
    }
    let tokens = hex::decode("010000000200000003000000").unwrap();
    let noncanonical = json!([
        64,
        OP,
        [3, 12],
        identity(&tokens),
        hex::encode(&tokens),
        false
    ]);
    assert!(open(&noncanonical).is_err());
    for malformed in [
        Value::Null,
        json!([[]]),
        json!([[0, 0, []]]),
        json!([[1024, 1, []]]),
        json!([[0, 1024, []]]),
        json!([[0, 0, [[0, 2]]]]),
        json!([[0, 1, [[0, 0]]]]),
        json!([[0, 1, [[0, 1, -1, 2]]]]),
        json!([[0, 10, []], [9, 1, []]]),
        json!([[2, 1, []], [1, 1, []]]),
        json!([[1, 0, [[1, 1]]], [1, 2, []]]),
        json!([[0, 1, [], 0]]),
        json!([[1.0, 1, []]]),
        json!([[u64::MAX, 1, []]]),
        json!([[0, -1, []]]),
    ] {
        assert!(compile(&q, &malformed, &json!(0)).is_err(), "{malformed}")
    }
    let dense = json!([[1, 1], [2, 2]].repeat(512));
    let recipe = patch(&dense, &json!([]));
    assert_eq!(recipe[4].as_str().unwrap().len(), HEX);
    compare(&recipe, &json!([]), &dense);
    let all: Vec<_> = (0..1024).map(|i| json!([i, 1, [[4, 1]]])).collect();
    compare(&recipe, &json!(all), &q);
}
