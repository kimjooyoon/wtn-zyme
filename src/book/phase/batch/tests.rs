use super::*;
use std::collections::BTreeMap;

fn build(rows: Value, cap: usize) -> R<Value> {
    compile(&"a5".repeat(32).into(), &rows, &json!(cap))
}

fn raw(rows: Value, cap: usize) -> Vec<u8> {
    let out = build(rows, cap).unwrap();
    assert_eq!(out[1], OP);
    let bytes = hex::decode(out[5].as_str().unwrap()).unwrap();
    let plan = Batch::open(&bytes, &post::revision(&out[4]).unwrap()).unwrap();
    assert_eq!(plan.revision(), [0xa5; 32]);
    assert_eq!(
        out,
        json!([
            64,
            OP,
            [ranges(&bytes).len(), plan.bounds(), plan.cost(), cap],
            bytes.len(),
            hex::encode(seal(&bytes)),
            hex::encode(&bytes),
            false
        ])
    );
    bytes
}

#[test]
fn selection_is_exact_and_never_trades_extra_reads_for_a_smaller_frame() {
    for step in [1100, -1100, 1024, -1024] {
        let spec = [9000, 1024, step, 7];
        let packed = build(json!([spec]), 512).unwrap();
        assert_eq!(
            packed,
            sweep::compile(&"a5".repeat(32).into(), &json!(spec), &json!(512)).unwrap()
        );
        let explicit: Vec<_> = (0..7).map(|i| [9000 + i * step, 1024]).collect();
        assert_eq!(build(json!(explicit), 512).unwrap(), packed);
    }
    for rows in [
        json!([[0, 1]]),
        json!([[0, 1], [1, 1]]),
        json!([[0, 7, 1, 3]]),
        json!([[9000, 1024, 64, 7]]),
        json!([[9000, 1024, -64, 7]]),
        json!([[23, 512, 0, 8]]),
        json!([[10, 99], [11, 99], [12, 100]]),
    ] {
        assert_eq!(build(rows, 512).unwrap()[1], OP);
    }
    assert_eq!(
        raw(json!([[31, 10, 0, 3]]), 512),
        raw(json!([[31, 10], [31, 10], [31, 10]]), 512)
    );
}

#[test]
fn all_coordinates_and_rows_fit_and_caps_precede_exposure() {
    let frame = raw(
        json!([[0, 32768], [32768, 32768], [65535, 1], [65535, 1], [1, 1]]),
        1024,
    );
    let b = Batch::open(&frame, &seal(&frame)).unwrap();
    let mut visits = 0;
    let v = b
        .snapshot(19, |n| {
            assert_eq!(usize::from(n), visits);
            visits += 1;
            None
        })
        .unwrap();
    assert_eq!(visits, 65536);
    assert_eq!(b.bounds(), [0, 65535]);
    assert_eq!(b.cost()[3], 65536);
    let answers = std::str::from_utf8(&v)
        .unwrap()
        .lines()
        .map(|l| {
            serde_json::from_str::<Value>(l).unwrap()["counts"]["missing"]
                .as_u64()
                .unwrap()
        })
        .collect::<Vec<_>>();
    assert_eq!(answers, [32768, 32768, 1, 1, 1]);
    for k in [v.len() - 1, v.len()] {
        let f = raw(
            json!([[0, 32768], [32768, 32768], [65535, 1], [65535, 1], [1, 1]]),
            k,
        );
        let a = Batch::open(&f, &seal(&f)).unwrap().snapshot(19, |_| None);
        if k == v.len() {
            assert_eq!(a.unwrap(), v)
        } else {
            assert_eq!(a, Err((4, 4)))
        }
    }
    let frame = raw(json!([[32768, 32768, 0, 1024]]), sweep::MAX_REPLY);
    assert_eq!(frame.len(), MAX_FRAME);
    let b = Batch::open(&frame, &seal(&frame)).unwrap();
    assert_eq!(b.positions(), sweep::MAX_READS);
    assert_eq!(b.cost(), [524288, 512, 33554432, 32768, 1]);
    let mut calls = 0;
    let actual = b
        .snapshot(0, |_| {
            calls += 1;
            None
        })
        .unwrap();
    assert_eq!(calls, 32768);
    assert_eq!(actual, b.indexed(&PhaseBook::default()).unwrap());
}

#[test]
fn no_gaps_or_duplicates_accessed_and_each_row_matches_independent_counts() {
    let label = |n: usize| {
        if n % 7 == 1 {
            None
        } else if n.is_multiple_of(3) {
            Some("cancelled")
        } else {
            Some("offered")
        }
    };
    let mut book = PhaseBook::default();
    book.apply([2, 0, 0, 1_000_000]).unwrap();
    for n in 0..4096 {
        if label(n).is_some() {
            assert_eq!(book.apply([5, 0, n as u64, 8]).unwrap()[0], 1);
            if n.is_multiple_of(3) {
                assert_eq!(book.apply([6, 0, n as u64, 0]).unwrap()[0], 1);
            }
        }
    }
    let mut paths = [false; 2];
    for shift in 0..64usize {
        for scale in [1, 3, 17, 107] {
            let mut rows = vec![[15, 1], [15, 1], [4095, 1], [64, 1], [0, 1]];
            for i in 0..39 {
                rows.push([(i * 97 + shift) % 2450, (i * 11 + shift) % scale + 1]);
            }
            if scale == 107 {
                rows.extend([[9, 2200]; 8]);
            }
            let bytes = raw(json!(rows), sweep::MAX_REPLY);
            let b = Batch::open(&bytes, &seal(&bytes)).unwrap();
            paths[usize::from(b.cost()[0] == b.cost()[1])] = true;
            let mut expected = Vec::new();
            let mut pending = [false; 4096];
            for [first, len] in rows {
                let mut counts = BTreeMap::new();
                pending[first..first + len].fill(true);
                for n in first..first + len {
                    *counts.entry(label(n).unwrap_or("missing")).or_insert(0) += 1;
                }
                serde_json::to_writer(&mut expected, &json!({"counts":counts,"day":0})).unwrap();
                expected.push(10)
            }
            assert_eq!(b.cost()[3], pending.iter().filter(|&&x| x).count());
            assert_eq!(
                b.snapshot(0, |id| {
                    let n = usize::from(id);
                    assert!(std::mem::take(&mut pending[n]));
                    label(n)
                })
                .unwrap(),
                expected
            );
            assert!(!pending.contains(&true));
            assert_eq!(b.indexed(&book).unwrap(), expected);
        }
    }
    assert_eq!(paths, [true, true]);
}

#[test]
fn unrepresentable_and_unapproved_shapes_fail() {
    for bad in [
        json!([]),
        json!([null]),
        json!([[65535, 2]]),
        json!([[1, 0]]),
        json!([[0, 32769]]),
        json!([[1, 1, 0, 1024], [0, 1]]),
        json!([[1, 3, i32::MAX, 3]]),
        json!([[0, 3, i32::MIN, 2]]),
        json!([[0, 1, 1, 1]]),
        json!([[0, 1, 0, 0]]),
        json!([[1, 1, 2]]),
        json!([[-1, 1]]),
        json!([[1, 1.0]]),
        json!([[0, 1, 0, 2, 0]]),
    ] {
        assert!(build(bad, 128).is_err());
    }
    for cap in [0, 1 << 21, usize::MAX] {
        assert!(build(json!([[1, 1]]), cap).is_err());
    }
    let bytes = raw(json!([[2, 1], [1, 14], [2, 1]]), 512);
    for n in 0..bytes.len() {
        assert!(Batch::open(&bytes[..n], &seal(&bytes)).is_err())
    }
    for i in 0..bytes.len() {
        let mut wrong = bytes.clone();
        wrong[i] ^= 1;
        assert!(Batch::open(&wrong, &seal(&bytes)).is_err());
    }
    for (i, pair) in [
        (HEAD, [255, 255, 2, 0]),
        (HEAD, [1, 0, 0, 0]),
        (HEAD, [0, 0, 1, 128]),
        (34, [0; 4]),
    ] {
        let mut wrong = bytes.clone();
        wrong[i..i + 4].copy_from_slice(&pair);
        assert!(Batch::open(&wrong, &seal(&wrong)).is_err())
    }
    let labels = [
        "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m",
    ];
    let b = Batch::open(&bytes, &seal(&bytes)).unwrap();
    assert_eq!(
        b.snapshot(0, |id| Some(labels[(id - 1) as usize % 13])),
        Err((31, 13))
    );
}
