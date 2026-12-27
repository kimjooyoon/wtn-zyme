#[test]
fn seeded_cancellation_and_arrival_windows_match_a_sliding_oracle() {
    let mut agent = fresh();
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0usize..1024 {
        let a = 1 + seed % 3;
        let b = 1 + (seed + 1) % 3;
        let c = 1 + (seed + 2) % 3;
        let mut trace = vec![];
        for bit in 0..10 {
            trace.extend(if seed & (1 << bit) == 0 {
                [a, b, 0]
            } else {
                [b, a, 0]
            });
        }
        let start = trace.len();
        trace.extend([a, b, 0, a, c, b, a, 0]);
        let n = trace.len();
        let intervals = [
            [a, 0, n],
            [b, 0, n],
            [c, 0, 2],
            [c, start, start + 2],
            [c, start + 2, n],
        ];
        let oracle = trace.windows(4).enumerate().find_map(|(at, window)| {
            (1..=3)
                .find(|w| {
                    !window.contains(w)
                        && (at..at + 4).all(|i| {
                            intervals
                                .iter()
                                .any(|&[id, s, e]| id == *w && (s..e).contains(&i))
                        })
                })
                .map(|w| [at, at + 4, w, window[3]])
        });
        assert_eq!(oracle, Some([start, start + 4, c, a]));
        let got = invoke(&mut agent, "fair_miss", &json!([[3, 4], trace, intervals]));
        assert_eq!(got[1], json!(oracle), "{seed}");
        assert!(seen.insert(trace));
    }
    assert_eq!(seen.len(), 1024);
}

#[test]
fn window_endpoints_and_sixty_fourth_writer_are_inclusive_for_service() {
    let good = json!([1, 0, 2, 3, 1, 0, 2, 3]);
    assert_eq!(
        run("fair_miss", json!([[3, 4], good, null])),
        json!([[3, 3, 3], null])
    );
    let mut trace: Vec<_> = (1..=64).chain([0]).cycle().take(4096).collect();
    let full = run("fair_miss", json!([[64, 65], trace, null]));
    assert_eq!(full[0], json!(vec![64; 64]));
    assert!(full[1].is_null());
    trace[63] = 0;
    let ready: Vec<_> = (1..=64).map(|w| [w, 0, 4096]).collect();
    let gap = run("fair_miss", json!([[64, 65], trace, ready]));
    assert_eq!(gap[1], json!([0, 65, 64, 0]));
    trace.push(1);
    bad("fair_miss", json!([[64, 65], trace, null]));
    assert_eq!(
        run("fair_miss", json!([[1, 2], [0, 1, 0, 0], null]))[1],
        json!([2, 4, 1, 0])
    );
    assert_eq!(
        run(
            "fair_miss",
            json!([[1, 2], [0, 0, 0], [[1, 0, 1], [1, 2, 3]]])
        )[1],
        Value::Null
    );
}

#[test]
fn unknown_dispatches_and_ambiguous_readiness_fail_closed() {
    for invalid in [
        json!([[2, 2], [1, 2], null]),
        json!([[2, 2], [1, 0, 3], null]),
        json!([[2, 3], [1, 0], null]),
        json!([[2, 1], [1, 0], null]),
        json!([[1, 2], [1, 0], [[1, 1, 2]]]),
        json!([[1, 2], [1, 0], [[1, 0, 2], [1, 1, 2]]]),
        json!([[1, 2], [1, 0], [[1, 0, 3]]]),
        json!([[65, 65], vec![0; 65], null]),
    ] {
        bad("fair_miss", invalid);
    }
}
