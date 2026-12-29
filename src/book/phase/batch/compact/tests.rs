use super::*;

fn oracle(rows: &[(usize, usize)]) -> (usize, usize) {
    let mut scores = vec![(1, 0)];
    for end in 1..=rows.len() {
        let mut best = (usize::MAX, usize::MAX);
        let delta = |i: usize| rows[i].0 as i32 - rows[i - 1].0 as i32;
        for start in (0..end).rev() {
            let (a, w) = rows[start];
            let n = end - start;
            if w != rows[end - 1].1 || n > 2 && delta(start + 1) != delta(end - 1) {
                break;
            }
            let bytes = if n == 1 {
                size(&json!([a, w]))
            } else {
                size(&json!([a, w, delta(end - 1), n]))
            }
            .unwrap();
            best = best.min((scores[start].0 + bytes + 1, scores[start].1 + 1));
        }
        scores.push(best)
    }
    scores[rows.len()]
}

#[test]
fn every_cut_and_legal_pair() {
    let atlas = [(0, 1), (1, 1), (2, 1), (65535, 1), (0, 2), (11, 1)];
    for mut idx in 0..atlas.len().pow(5) {
        let rows = std::array::from_fn::<_, 5, _>(|_| {
            let row = atlas[idx % atlas.len()];
            idx /= atlas.len();
            row
        });
        let p = solver::Plan::<{ solver::SHORT }>::solve(rows.into_iter());
        assert_eq!((p.bytes, p.groups), oracle(&rows), "{rows:?}");
        let v = p.emit(rows.into_iter()).unwrap();
        assert_eq!(size(&v).unwrap(), p.bytes);
        assert_eq!(runs::directory(&v), runs::directory(&json!(rows)));
    }
    for (a, d, n) in [(7, 2, 5), (9, 1, 6), (120, -10, 8), (99, 0, 10), (60, 3, 6)] {
        let mut rows = vec![(1, 3), (4, 3)];
        rows.extend((0..n).map(|i| ((a + i * d) as usize, 3)));
        let p = solver::Plan::<{ solver::SHORT }>::solve(rows.iter().copied());
        assert_eq!((p.bytes, p.groups), oracle(&rows))
    }
}

#[test]
fn decimal_transitions_and_quote_only() {
    let cap = json!(14337);
    for n in [1, 2, 3, 9, 10, 63, 64, 65, 99, 100, 999, 1000, 1024] {
        let data = json!([[32768, 32768, 0, n]]);
        let full = compile(&data, &cap).unwrap();
        let bytes = size(&full[4]).unwrap();
        assert_eq!(full[2], json!([0, n, 1, size(&data).unwrap(), bytes]));
        assert_eq!(compile(&data, &json!(bytes)).unwrap(), full);
        for limit in [0, bytes - 1] {
            let mut expected = full.clone();
            expected[4] = Value::Null;
            assert_eq!(compile(&data, &json!(limit)).unwrap(), expected);
        }
        let again = compile(&full[4], &cap).unwrap();
        assert_eq!(full[3], again[3]);
        assert_eq!(full[4], again[4]);
    }
    let irreducible = json!(
        [
            [10000, 10000],
            [20000, 20000],
            [30000, 10000],
            [20000, 20000]
        ]
        .repeat(256)
    );
    assert_eq!(
        compile(&irreducible, &cap).unwrap()[2],
        json!([0, 1024, 1024, 14337, 14337])
    );
    assert_eq!(
        compile(&json!([[65535, 1, -65535, 2]]), &cap).unwrap()[4],
        json!([[65535, 1], [0, 1]])
    );
    assert_eq!(
        compile(&json!([[0, 1], [65535, 1]]), &cap).unwrap()[4],
        json!([[0, 1, 65535, 2]])
    );
}

#[test]
fn ranges_only_from_exact_receipt() {
    let cap = json!(14337);
    let pin = json!("ab".repeat(32));
    let lim = json!(65536);
    let other = json!("4c".repeat(32));
    let mut seen = vec![];
    for rows in [
        json!([[1, 512, 512, 3]]),
        json!([[3, 2], [1, 6]]),
        json!([[1, 5, 0, 12], [32, 1], [30, 1]]),
    ] {
        let plain = compile(&rows, &cap).unwrap();
        for old in [
            super::super::compile(&pin, &rows, &lim).unwrap(),
            runs::compile(&pin, &rows, &lim).unwrap(),
        ] {
            seen.push(old[1].as_u64().unwrap());
            let out = compile(&old, &cap).unwrap();
            assert_eq!(out[2][0], old[1]);
            assert_eq!(out[2][3], size(&old).unwrap());
            assert_eq!(out[3], plain[3]);
            assert_eq!(out[4], plain[4]);
            assert_eq!(out[5], false);
            assert_eq!(
                runs::compile(&other, &rows, &lim),
                runs::lower(&other, &out[4], &lim)
            );
            let a = super::super::poststate([12; 32], &rows).unwrap();
            let b = super::super::poststate([12; 32], &out[4]).unwrap();
            assert_eq!((a.frame, a.shape, a.info), (b.frame, b.shape, b.info));
            for (ptr, val) in [
                ("/0", json!(63)),
                ("/1", json!(131)),
                ("/2/0", json!(0)),
                ("/2/1", json!([0, 0])),
                ("/2/2", json!([])),
                ("/2/3", json!(0)),
                ("/3", json!(1)),
                ("/4", other.clone()),
                ("/4", json!(old[4].as_str().unwrap().to_uppercase())),
                ("/5", json!(old[5].as_str().unwrap().to_uppercase())),
                ("/5", Value::Null),
                ("/6", json!(true)),
            ] {
                let mut bad = old.clone();
                *bad.pointer_mut(ptr).unwrap() = val;
                assert!(compile(&bad, &json!(0)).is_err(), "{ptr}");
            }
        }
    }
    seen.sort();
    seen.dedup();
    assert_eq!(seen, [126, 127, 130]);
}

#[test]
fn malformed_never_quotes() {
    for v in [
        json!(null),
        json!([]),
        json!([64]),
        json!([[0, 0]]),
        json!([[0, 1, 1, 1]]),
        json!([[0, 1, -1, 2]]),
        json!([[65535, 2]]),
        json!([[1, 1, 0, 1024], [0, 1]]),
        json!([[2, 32769]]),
        json!([[0, 1, 2, 0]]),
    ] {
        assert!(compile(&v, &json!(0)).is_err())
    }
    for v in [json!(-1), json!(1.1), Value::Null] {
        assert!(compile(&json!([[0, 1]]), &v).is_err())
    }
}

#[test]
fn short_and_full_cut_tables_yield_the_same_bytes() {
    assert_eq!(std::mem::size_of::<[u16; solver::SHORT]>(), 128);
    for n in [1, 2, 3, 4, 60, 63, 64, 65, 513, 1024] {
        let rows: Vec<_> = (0..n)
            .map(|i| ((i * 17 + 9) % 61, 1 + (i / 5) % 3))
            .collect();
        let baseline = solver::Plan::<{ sweep::MAX_ROWS }>::solve(rows.iter().copied());
        let expected = baseline.emit(rows.iter().copied()).unwrap();
        let input = json!(rows);
        let full = compile(&input, &json!(baseline.bytes)).unwrap();
        assert_eq!(full[4], expected);
        assert_eq!(full[2][2], baseline.groups);
        assert_eq!(full[2][4], baseline.bytes);
        let q = compile(&input, &json!(baseline.bytes - 1)).unwrap();
        assert_eq!(q[2], full[2]);
        assert_eq!(q[3], full[3]);
        assert!(q[4].is_null());
    }
}
