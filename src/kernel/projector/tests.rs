use crate::{award::PROGRAM, compile};

fn trace(row: &[u64; 7]) -> u64 {
    let [op, a, b, r, x, y, s] = *row;
    if a == 0 || b == 0 || r == 0 || [a, b, r] != [x, y, s] {
        return 0;
    }
    match (op, r % 2) {
        (0, 1) => r,
        (1, 1) | (2, 0) => r.checked_add(1).unwrap_or(0),
        _ => 0,
    }
}

#[test]
fn seven_inputs_preserve_sparse_reordered_and_repeated_columns() {
    let words: Vec<_> = (0..7 * 192u64)
        .map(|i| i.wrapping_mul(0x9e3779b97f4a7c15))
        .collect();
    for slots in [&[6][..], &[6, 0, 6], &[4, 1, 6, 2, 5, 0, 3, 2]] {
        let src = slots.iter().flat_map(|&s| [10, s, 48]).collect::<Vec<_>>();
        let plan = compile(&src).unwrap();
        assert_eq!(plan.arity(), 7);
        let mut k = plan.kernel().unwrap();
        let mut out = vec![0; 192 * slots.len()];
        k.batch(&words, &mut out).unwrap();
        let held = k.memory();
        for n in (0..=192).rev() {
            out.fill(u64::MAX);
            let cut = n * slots.len();
            k.batch(&words[..7 * n], &mut out[..cut]).unwrap();
            for (i, value) in out[..cut].iter().enumerate() {
                let src = (i / slots.len()) * 7 + usize::from(slots[i % slots.len()]);
                assert_eq!(*value, words[src]);
            }
            assert!(out[cut..].iter().all(|&v| v == u64::MAX));
            assert_eq!(k.memory(), held);
        }
    }
}

#[test]
fn seven_inputs_report_the_original_failure_row_and_recover() {
    let p = compile(&[10, 6, 10, 0, 32, 48]).unwrap();
    let mut k = p.kernel().unwrap();
    let mut rows = [[1; 7]; 193];
    let mut out = [0; 193];
    for i in [0, 1, 63, 64, 65, 127, 128, 191, 192] {
        rows[i][6] = u64::MAX;
        assert_eq!(k.batch(rows.as_flattened(), &mut out), Err((7, i)));
        rows[i][6] = 1;
        k.batch(rows.as_flattened(), &mut out).unwrap();
        assert_eq!(out, [2; 193]);
    }
}

#[test]
fn whole_domain_partitions_aliases_and_group_boundaries() {
    let mut rows = Vec::new();
    for r in [0, 1, 2, 3, 4, 1 << 63, u64::MAX - 2, u64::MAX - 1, u64::MAX] {
        for op in [0, 1, 2, 3, u64::MAX] {
            for mask in 0..32u64 {
                let a = mask & 1;
                let b = (mask & 2) << 61;
                rows.push([op, a, b, r, a ^ (mask & 4), b ^ (mask & 8), r ^ (mask & 16)]);
            }
        }
    }
    let n = rows.len();
    rows.extend([[0, 1, 3, 1, 1, 3, 1]; 65]);
    rows.extend([[1, 1, 3, 1, 1, 3, 2]; 65]);
    let expected: Vec<_> = rows.iter().map(trace).collect();
    let p = compile(PROGRAM).unwrap();
    let mut kernel = p.projector().unwrap();
    assert!(kernel.fused());
    for len in [0, 1, 2, 3, 4, 5, 63, 64, 65, n, n + 64, n + 129, n + 130] {
        let mut got = vec![42; len];
        kernel.batch(rows[..len].as_flattened(), &mut got).unwrap();
        assert_eq!(got, &expected[..len]);
    }
    for (n, m) in [(0, 1), (1, 0), (6, 1), (7, 0), (7, 2), (8, 1), (15, 2)] {
        let mut out = vec![777; m];
        assert_eq!(kernel.batch(&[13; 15][..n], &mut out), Err((25, n)));
        assert_eq!(out, vec![777; m]);
    }
}

#[test]
fn semantic_admission_and_exact_generic_failures() {
    let mut other = PROGRAM.to_vec();
    let n = other.len();
    other.insert(n - 2, 5);
    other[0..4].copy_from_slice(&PROGRAM[4..8]);
    other[4..8].copy_from_slice(&PROGRAM[0..4]);
    assert!(compile(&other).unwrap().projector().unwrap().fused());
    let mut changed = PROGRAM.to_vec();
    changed[1] = 2;
    let p = compile(&changed).unwrap();
    let mut k = p.projector().unwrap();
    assert!(!k.fused());
    let row = [0, 0, 1, 1, 0, 1, 1];
    let mut out = [0];
    k.batch(&row, &mut out).unwrap();
    assert_eq!(out, [1]);
    assert_eq!(trace(&row), 0);
    let mut unsafe_add = PROGRAM.to_vec();
    let at = unsafe_add
        .windows(8)
        .position(|s| s == (u64::MAX - 1).to_le_bytes())
        .unwrap();
    unsafe_add[at] = 255;
    let p = compile(&unsafe_add).unwrap();
    let mut k = p.projector().unwrap();
    assert!(!k.fused());
    let mut rows = [[0, 1, 1, 1, 1, 1, 1]; 129];
    rows[63] = [1, 1, 1, u64::MAX, 1, 1, u64::MAX];
    let mut out = [222; 129];
    assert_eq!(k.batch(rows.as_flattened(), &mut out), Err((7, 63)));
    assert_eq!(out[..63], [1; 63]);
    assert_eq!(out[63..], [222; 66]);
    let p = compile(&[10, 0, 10, 1, 38, 48]).unwrap();
    let mut k = p.projector().unwrap();
    assert_eq!(k.batch(&[3, 2, 7, 0], &mut out[..2]), Err((7, 1)));
    assert_eq!(&out[..2], &[1, 1]);
}

#[test]
fn changed_graph_never_assumes_the_original_result() {
    let mut seen = [0; 2];
    for (at, byte) in PROGRAM.iter().enumerate() {
        for replacement in [
            0, 1, 2, 3, 5, 6, 32, 35, 39, 40, 41, 42, 45, 46, 128, 129, 130, 255,
        ] {
            if replacement == *byte {
                continue;
            }
            let mut src = PROGRAM.to_vec();
            src[at] = replacement;
            let Ok(p) = compile(&src) else { continue };
            let Ok(mut k) = p.projector() else { continue };
            if p.arity() != 7 || p.graph.roots.len() != 1 {
                continue;
            }
            seen[usize::from(k.fused())] += 1;
            let mut g = p.kernel().unwrap();
            for rev in [0, 1, 2, 7, 8, u64::MAX - 1, u64::MAX] {
                let rows = [0, 1, 2, 3, u64::MAX].map(|op| [op, 3, 9, rev, 3, 9, rev]);
                let mut x = [101; 5];
                let mut y = x;
                assert_eq!(
                    k.batch(rows.as_flattened(), &mut x),
                    g.batch(rows.as_flattened(), &mut y)
                );
                assert_eq!(x, y);
            }
        }
    }
    assert!(seen[0] >= 50);
}
