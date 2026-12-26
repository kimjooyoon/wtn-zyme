use serde_json::{Value, json, to_vec};

pub const REV: &str = "0123456789abcdef0123456789abcdef01234567";
pub const ALT: &str = "0123456789abcdef0123456789abcdef01234568";

pub fn metadata() -> Value {
    json!([
        ALT,
        "c".repeat(64),
        [1, "cpu", "host", "system", "rust", 1, 1],
        "run",
        "job"
    ])
}

pub fn silent(k: usize) -> Value {
    let (phase, start, end) = [(0, 0, 1), (2, 0, 2), (3, 2, 3)][k];
    json!([
        phase,
        0,
        false,
        true,
        0,
        0,
        0,
        [1, 2, start, end, 4, 4],
        k == 2
    ])
}

pub fn context_size(rev: &Value, rows: &Value) -> usize {
    to_vec(&json!({"call":"impact","args":[189,rev,rows],"tokens":2048}))
        .unwrap()
        .len()
}

pub fn cases() -> Vec<(Value, Value)> {
    let (early, tie, after) = (silent(0), silent(1), silent(2));
    let rev = json!(REV);
    let mut all = vec![];
    let full = json!([early, tie, after]);
    for r in [
        json!(REV),
        json!(ALT),
        json!("0".repeat(40)),
        json!("f".repeat(40)),
        json!("A".repeat(40)),
        json!("g".repeat(40)),
        json!("f".repeat(39)),
        json!("0".repeat(41)),
        json!("a".repeat(39) + " "),
        json!("a".repeat(39) + "\0"),
        json!("a".repeat(37) + "\u{ff41}"),
        json!(["0".repeat(40)]),
        Value::Null,
    ] {
        all.push((r, full.clone()));
    }
    all.push((Value::Null, Value::Null));
    let mut push = |rows: Value| all.push((rev.clone(), rows));
    push(Value::Null);
    push(json!([]));
    push(json!([early]));
    push(json!([tie]));
    push(json!([after]));
    push(json!([early, tie]));
    push(json!([early, after, tie]));
    push(json!([tie, early, after]));
    push(json!([tie, after, early]));
    push(json!([after, early, tie]));
    push(json!([after, tie, early]));
    for k in 0..3 {
        for phase in 0..=3 {
            for method in 0..=4 {
                for claim in [false, true] {
                    let mut r = silent(k);
                    r[0] = json!(phase);
                    r[1] = json!(method);
                    r[2] = json!(phase % 2 == 0);
                    r[3] = json!(method > 0);
                    r[8] = json!(claim);
                    push(json!([early, tie, r, after]));
                }
            }
        }
    }
    for i in 0..9 {
        let mut row = after.clone();
        row[i] = Value::Null;
        push(json!([early, tie, row, after]));
    }
    for i in 0..6 {
        let mut row = early.clone();
        row[7][i] = json!(-1);
        push(json!([early, row]));
    }
    for row in [
        Value::Null,
        json!(17),
        json!([]),
        json!([0, 0, false, true, 0, 0, 0, [1, 2, 0, 1, 4, 4]]),
        json!([0, 0, false, true, 0, 0, 0, [1, 2, 0, 1, 4, 4], false, 0]),
    ] {
        push(json!([early, after, row]));
    }
    let mut wrong = tie.clone();
    wrong[8] = json!(true);
    let mut crossed = early.clone();
    crossed[7][3] = json!(3);
    crossed[8] = json!(true);
    push(json!([wrong, crossed]));
    push(json!([crossed, wrong]));
    push(json!([early, tie, after, wrong, crossed]));
    push(json!([early, tie, after, crossed, wrong]));
    for (field, value) in [
        (0, json!(4)),
        (1, json!(5)),
        (2, json!(0)),
        (3, json!(1)),
        (4, json!(1.5)),
        (5, json!(-1)),
        (6, json!("7")),
        (8, json!(0)),
    ] {
        let mut r = wrong.clone();
        r[field] = value;
        push(json!([early, tie, r]));
    }
    for offsets in [
        json!([1, 2, 0, 1, 4]),
        json!([1, 2, 0, 1, 4, 4, 4]),
        json!([3, 2, 0, 1, 4, 4]),
        json!([1, 2, 2, 2, 4, 4]),
        json!([1, 2, 2, 1, 4, 4]),
        json!([1, 2, 0, 1, 0, 4]),
        json!([1, 2, 0, 1, 5, 4]),
        json!([1, 2, 1, 3, 4, 4]),
        json!([2, 2, 4, 5, 5, 5]),
        json!([0, 0, 0, 1, 1, 1]),
        json!([0, 2, 0, 1, 1, 1]),
    ] {
        let mut r = after.clone();
        r[7] = offsets;
        push(json!([early, tie, r, after]));
    }
    let m = u64::MAX;
    for h in [1u64 << 53, (1u64 << 53) + 1, m] {
        push(json!([
            early,
            tie,
            [
                1,
                4,
                true,
                false,
                h,
                m,
                h,
                [m, m, m - 2, m - 1, m, m],
                false
            ],
            [2, 4, true, false, h, m, h, [m, m, m - 1, m, m, m], false],
            [
                3,
                4,
                true,
                false,
                h,
                m,
                h,
                [m - 1, m - 1, m - 1, m, m, m],
                true
            ]
        ]));
    }
    for size in [(1 << 18) - 1, 1 << 18, (1 << 18) + 1] {
        let mut rows = json!([early, tie, after]);
        rows[2][8] = json!("");
        rows[2][8] = json!("x".repeat(size - context_size(&rev, &rows)));
        assert_eq!(context_size(&rev, &rows), size);
        push(rows);
    }
    for (n, tail) in [
        (4095, vec![]),
        (4096, vec![]),
        (4095, vec![after]),
        (4095, vec![wrong.clone()]),
        (4095, vec![crossed]),
        (4096, vec![wrong]),
        (4097, vec![]),
    ] {
        let mut rows = vec![early.clone(); n];
        rows.extend(tail);
        push(Value::Array(rows));
    }
    all
}
