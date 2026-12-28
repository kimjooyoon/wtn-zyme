use super::*;

fn check(rows: Value) {
    let pin = json!("6c".repeat(32));
    let cap = json!(sweep::MAX_REPLY);
    let expected = runs::compile(&pin, &rows, &cap);
    assert_eq!(compile(&pin, &rows, &cap), expected, "{rows}");
    if expected.is_err() {
        return;
    }
    let bytes = runs::directory(&rows).unwrap();
    let t = Tape::program(&bytes).unwrap();
    if t.streaming() {
        let bounded = t.bounded([108; 32], sweep::MAX_REPLY);
        let mut raw = Vec::new();
        t.original(&[108; 32], |b| raw.extend_from_slice(b));
        let reference = Batch::parse(&raw).unwrap();
        assert_eq!(reference.bounds, bounded.bounds);
        assert_eq!(reference.cost(), t.prices(&bounded), "{rows}");
        assert_eq!(reference.cost()[3], bounded.lookups(), "{rows}");
    }
}

#[test]
fn tile_boundaries_merges_and_selector_equivalence() {
    for rows in [
        json!([[65535, 1, -65535, 2], [0, 1, 0, 1022]]),
        json!([[0, 32768, 0, 1024]]),
        json!([[32768, 32768, -1, 1024]]),
        json!([[65535, 1, -1, 1024]]),
        json!([[65535, 1, -32767, 3]]),
        json!([[0, 1, 32767, 3]]),
        json!([[64, 64, 64, 1023], [0, 64]]),
        json!([[4095, 1], [4096, 1], [4097, 1, 1, 120]]),
        json!([[0, 4096, 4096, 16], [65535, 1], [0, 1], [1, 63], [64, 1]]),
        json!([[0, 1, 1, 8], [8, 1], [9, 1, 1, 10], [0, 1], [0, 1], [0, 1]]),
        json!([[0, 1, 3, 4], [0, 3, 3, 4], [65535, 1]]),
        json!([
            [0, 5, 0, 9],
            [0, 6],
            [1, 7],
            [1, 8],
            [0, 9],
            [0, 10],
            [1, 11],
            [2, 12],
            [5, 13]
        ]),
        json!([
            [0, 1, 1, 4],
            [0, 2, 3, 2],
            [0, 4, 3, 2],
            [0, 5, 3, 2],
            [0, 6, 3, 2]
        ]),
    ] {
        check(rows)
    }
    let mut seed = 9123u32;
    let mut next = |bound| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) % bound
    };
    for i in 0..1536 {
        let mut rows = Vec::new();
        for _ in 0..1 + i % 8 {
            let n = 3 + next(122u32);
            let width = 1 + next(32768);
            let d = next((65536 - width) / (n - 1) + 1);
            let span = d * (n - 1);
            let a = next(65537 - width - span);
            rows.push(if next(2) == 0 {
                json!([a, width, d, n])
            } else {
                json!([a + span, width, -(d as i32), n])
            });
        }
        check(Value::Array(rows));
    }
}

#[test]
fn preserve_invalid_input_and_preflight_order() {
    for pin in [json!(0), json!("00".repeat(32))] {
        for cap in [json!(0), json!(1), json!(1048577), json!(null)] {
            for rows in [
                json!({}),
                json!([]),
                json!([[1]]),
                json!([[0, 1, 0, 1024], [0, 1]]),
                json!([[65535, 2]]),
                json!([[0, 32769]]),
                json!([[1, 2, -2, 2]]),
                json!([[10, 3, 1, 1]]),
                json!([[0, 2, 0, 0]]),
                json!([[1, 3, 2147483647, 9]]),
                json!([[1, 3, 0, 9], [0, 0]]),
                json!([[8, 3, 0, 3]]),
                Value::Array(vec![json!([0, 1]); 1025]),
            ] {
                assert_eq!(compile(&pin, &rows, &cap), runs::compile(&pin, &rows, &cap));
            }
        }
    }
}
