fn direct(e: &mut Evidence) {
    for add in [true, false] {
        for i in 0..=LANES {
            let mut x = Block(std::array::from_fn(|j| 101 + j as u64));
            let mut y = Block(std::array::from_fn(|j| 1 + 2 * (j % 43) as u64));
            if i < LANES {
                x.0[i] = if add { u64::MAX } else { 0 };
                y.0[i] = 1;
            }
            let mut dst = Block([0x7654; LANES]);
            let ok = if add {
                arm::checked::<true>(&x, &y, &mut dst)
            } else {
                arm::checked::<false>(&x, &y, &mut dst)
            };
            assert_eq!(ok, i == LANES);
            for j in 0..LANES {
                let expected = if add {
                    x.0[j].wrapping_add(y.0[j])
                } else {
                    x.0[j].wrapping_sub(y.0[j])
                };
                assert_eq!(dst.0[j], expected);
            }
            if i >= 63 {
                e.fact(
                    format!("mask{}", e.masks),
                    format!(
                        "arm {add} {:?} {:?} {:?} {ok} = true := by decide +kernel",
                        x.0, y.0, dst.0
                    ),
                );
            }
            e.masks += 1;
        }
    }
    for n in [0usize, 1, 7, 8, 9, 15, 16, 17, 63, 64, 65, 127, 128, 129] {
        for bias in [0u64, 1, 17, u64::MAX] {
            for at in 0..=n {
                if bias == 0 && at != n {
                    continue;
                }
                let mut src = (0..n)
                    .map(|i| (i as u64).min(u64::MAX - bias))
                    .collect::<Vec<_>>();
                if at < n {
                    src[at] = u64::MAX - bias + 1;
                }
                let mut dst = vec![555; n];
                let got = arm::add_constant(&src, &mut dst, bias);
                assert_eq!(got, if at == n { Ok(()) } else { Err((7, at)) });
                for (j, &x) in src.iter().enumerate() {
                    assert_eq!(
                        dst[j],
                        if j < at {
                            x.checked_add(bias).unwrap()
                        } else {
                            555
                        }
                    );
                }
                if bias == 17 && n == 17 && [7, 8, 13, 16, 17].contains(&at) {
                    let blocks = src
                        .chunks_exact(8)
                        .map(|part| format!("vector 1 {part:?}"))
                        .collect::<Vec<_>>()
                        .join(",");
                    let tail = src.chunks_exact(8).remainder();
                    let error = if at == n {
                        "none".into()
                    } else {
                        format!("some {at}")
                    };
                    e.fact(format!("constant{}",e.bias),format!("let t := addConstant {bias} [{blocks}] {tail:?}; t.fault = {error} ∧ writeBack (fun x => [x]) t (List.replicate {n} 555) = {dst:?} := by\n  rw [bias_eq]\n  decide +kernel"));
                }
                e.bias += 1;
            }
        }
    }
    for (x, y) in [(0, 1), (1, 0), (1, 3), (3, 1)] {
        let mut banks: [Block; 4] = std::array::from_fn(|_| Block([99; 64]));
        let src = (0..128u64)
            .map(|i| if i % 2 == 0 { i } else { u64::MAX - i })
            .collect::<Vec<_>>();
        arm::split(&src, &mut banks, x, y);
        for (k, bank) in banks.iter().enumerate() {
            for i in 0..LANES {
                assert_eq!(
                    bank.0[i],
                    if k == x {
                        src[2 * i]
                    } else if k == y {
                        src[2 * i + 1]
                    } else {
                        99
                    }
                );
            }
        }
        let mut out = vec![0; 128];
        arm::merge(&banks[x], &banks[y], &mut out);
        assert_eq!(src, out);
        arm::merge(&banks[x], &banks[x], &mut out);
        for i in 0..LANES {
            assert_eq!(out[2 * i..2 * i + 2], [src[2 * i]; 2]);
        }
        e.shuffles += 1;
    }
}

fn scalar(plan: &Plan, x: &[u64]) -> R<Vec<u64>> {
    Ok(plan
        .eval_with(x, &[])?
        .into_iter()
        .map(|row| {
            if row[0] == 5 {
                u64::from(row[1].as_bool().unwrap())
            } else {
                assert_eq!(row[0], 0);
                row[1].as_u64().unwrap()
            }
        })
        .collect())
}

fn compare(
    e: &mut Evidence,
    index: usize,
    plan: &Plan,
    k: &mut Kernel<'_>,
    args: &[Vec<u64>],
    record: bool,
) -> Option<usize> {
    let width = k.width();
    let flat = args.iter().flatten().copied().collect::<Vec<_>>();
    assert_eq!(flat.len(), args.len() * plan.arity());
    let initial = (0..args.len() * width)
        .map(|i| 90000 + i as u64)
        .collect::<Vec<_>>();
    let mut actual = initial.clone();
    let mut expected = initial.clone();
    let mut failure = None;
    for (j, x) in args.iter().enumerate() {
        match scalar(plan, x) {
            Ok(values) => expected[j * width..(j + 1) * width].copy_from_slice(&values),
            Err((code, _)) => {
                assert_eq!(code, 7);
                failure = Some(j);
                break;
            }
        }
    }
    let outcome = k.batch(&flat, &mut actual);
    assert_eq!(outcome, failure.map_or(Ok(()), |j| Err((7, j))));
    assert_eq!(actual, expected);
    if record {
        e.sample(index, args, &initial, &actual, failure);
    }
    e.batches += 1;
    e.rows += args.len();
    e.errors += usize::from(failure.is_some());
    failure
}

fn mixed(e: &mut Evidence, agent: &mut Agent) {
    let (i, p) = e.packet(
        agent,
        vec![
            vec![10, 0],
            vec![10, 1],
            vec![32, 0, 1],
            vec![33, 0, 1],
            vec![48, 2],
            vec![48, 3],
        ],
    );
    let mut k = p.kernel().unwrap();
    let mut xs = vec![vec![6, 2]; 64];
    xs[63] = vec![u64::MAX, 1];
    xs[1] = vec![1, 2];
    assert_eq!(scalar(&p, &xs[63]), Err((7, 2)));
    assert_eq!(scalar(&p, &xs[1]), Err((7, 3)));
    let first = compare(e, i, &p, &mut k, &xs, true).unwrap();
    assert_eq!(first, 1);
    e.collision = vec![63, 1, first];
    e.fact("counterexample".into(),"obs0.err = some 1 ∧ obs0.err ≠ some 63 ∧ ∃ pre x post ys, obs0.args.map lookup = pre ++ x::post ∧ pre.length = 1 ∧ pre.mapM (Zyme.invoke p0) = some ys ∧ Zyme.invoke p0 x = none ∧ obs0.actual = writeBack words ⟨ys,some 1⟩ obs0.old := disagreement capture0 (by decide +kernel) (by decide +kernel) (by decide +kernel) (by decide)".into());
    let ok = vec![vec![6, 2]; 64];
    assert_eq!(compare(e, i, &p, &mut k, &ok, true), None);
}
