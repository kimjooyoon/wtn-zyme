use super::*;

fn data() -> [Pair; 4] {
    [999, 4000, 999, 8000].map(|n| {
        std::array::from_fn(|j| {
            let j = j as u64;
            std::array::from_fn(|i| {
                [
                    i as u64,
                    (i % 2) as u64,
                    1_000_000 + j,
                    1_000_000 + j,
                    n + j,
                    n + j,
                ]
            })
        })
    })
}

fn measured(second: [Pair; 4], block: bool) -> Result<Index> {
    let mut cards = OPS.map(|op| Card {
        op: Some(op),
        arm: [true; 2],
        blocked: block.then(|| "bridge_binary_mismatch".to_string()),
        ..Default::default()
    });
    observe(&mut cards, 0, "a".into(), &data())?;
    observe(&mut cards, 1, "b".into(), &second)?;
    let mut idx = Index {
        epoch: String::new(),
        proof: Value::Null,
        images: Compared::default(),
        series: Default::default(),
    };
    for (id, c) in IDS.into_iter().zip(cards) {
        idx.series[2].insert(id.into(), c);
    }
    Ok(idx)
}

#[test]
fn p95_is_observed_per_run_and_one_compile_never_overrides_a_hold() -> Result<()> {
    let mut samples = data();
    samples[2][0][0][4] = 9999;
    samples[2][0][0][5] = 99999;
    let mut idx = measured(samples, true)?;
    idx.proof = json!(["revision", "digest", "platform", [73, 1], [81, 2]]);
    let q = |op| [json!("cost"), json!(op), json!("holdout")];
    assert!(idx.batch(&q(130)).is_none());
    let cost = idx.series[2]
        .get_mut(IDS[2])
        .unwrap()
        .batch
        .as_mut()
        .unwrap();
    assert!(cost.compile(1, 0, &json!(0)).is_err());
    cost.compile(1, 0, &json!(2))?;
    cost.compile(1, 1, &json!(u64::MAX))?;
    let result = idx.batch(&q(130)).unwrap();
    assert_eq!(
        result[2],
        json!([
            73,
            1,
            [1_000_000, 999],
            [1_000_000, 99999],
            2,
            1001,
            true,
            false
        ])
    );
    assert_eq!(
        result[3],
        json!([
            81,
            2,
            [1_000_001, 1000],
            [1_000_001, 1000],
            u64::MAX,
            null,
            true,
            null
        ])
    );
    assert_eq!(result[4][1], "bridge_binary_mismatch");
    assert_eq!(result[4][3], json!([false, false]));
    assert!(idx.selected(1).is_none());
    let stdin = idx.batch(&q(138)).unwrap();
    assert_eq!(stdin[0][4], "identical_stdin");
    assert_eq!(
        stdin[2],
        json!([
            73,
            1,
            [1_000_000, 8000],
            [1_000_000, 8000],
            null,
            null,
            false,
            null
        ])
    );
    assert!(idx.batch(&q(129)).is_none());
    assert!(
        idx.batch(&[json!("cost"), json!(130), json!("other")])
            .is_none()
    );
    Ok(())
}

#[test]
fn only_raw_to_raw_gets_stdin_credit_and_no_borrowing_from_127() -> Result<()> {
    let idx = measured(data(), false)?;
    assert_eq!(idx.selected(0), Some(0));
    assert_eq!(idx.selected(1), Some(2));
    assert_eq!(idx.selected(2), Some(3));
    let v = idx.batch(&[]).unwrap();
    assert_eq!(v[1][3], json!([true, true]));
    assert_eq!(v[2][3], json!([true, true]));
    assert_eq!(v[3][3], json!([false, false]));
    assert_eq!(v[3][1], "identical_stdin");
    let mut bad = data();
    for row in &mut bad[3][1] {
        row[4] = 1_000_002;
    }
    let current = measured(bad, false)?;
    assert_eq!(current.selected(1), Some(2));
    assert_eq!(current.selected(2), None);
    assert_eq!(current.series[2][IDS[3]].arm, [true, false]);
    assert!(
        !current
            .batch(&[json!("stdin")])
            .unwrap()
            .iter()
            .any(|v| v.to_string().contains("batch_130"))
    );
    for scope in [json!("raw"), json!(138), Value::Null] {
        assert!(current.batch(&[scope]).is_none())
    }
    Ok(())
}

#[test]
fn no_loss_means_both_metrics_and_both_runs_even_when_wire_is_smaller() -> Result<()> {
    for metric in [4, 5] {
        let mut changed = data();
        for run in &mut changed[2] {
            for row in run {
                row[metric] = 4002
            }
        }
        let index = measured(changed, false)?;
        assert_eq!(index.selected(1), Some(1));
        assert_eq!(index.series[2][IDS[2]].thousand(), [false; 2]);
    }
    let mut equal = data();
    for run in &mut equal[2] {
        for row in run {
            row[4] = 3999;
            row[5] = 3999;
        }
    }
    assert_eq!(measured(equal, false)?.selected(1), Some(2));
    let mut loss = data();
    loss[1][1][4][5] = 2_000_000;
    loss[2][1][5][5] = 2_000_000;
    assert_eq!(measured(loss, false)?.selected(1), None);
    Ok(())
}

#[test]
fn reject_misaligned_wtn_reordered_replayed_and_unrelated_measurements() -> Result<()> {
    for k in 1..4 {
        for col in 0..4 {
            let mut changed = data();
            changed[k][1][17][col] += 1;
            assert!(measured(changed, false).is_err());
        }
    }
    let mut copied = data();
    for pair in &mut copied {
        pair[1] = pair[0]
    }
    let idx = measured(copied, false)?;
    for c in idx.series[2].values() {
        assert_eq!(c.reason(), Some("identical_series"));
    }
    let idx = measured(data(), true)?;
    for i in 0..3 {
        assert_eq!(idx.selected(i), None);
    }
    let mut rows = NAMES.map(|n| json!([n,"route",{"selected":126,"dispatch":true}]));
    idx.batch_routes(&mut rows).unwrap();
    for (i, r) in rows.iter().enumerate() {
        let c = &idx.series[2][IDS[i]];
        assert!(c.costs.is_empty());
        assert_eq!(c.arm, [true; 2]);
        assert_eq!(r[2]["decision"], "bridge_binary_mismatch");
        assert!(r[2]["selected"].is_null());
        assert_eq!(r[2]["fallback"], WTN);
        assert_eq!(r[2]["authority"], json!([]));
        for k in [
            "dispatch",
            "promote",
            "retry",
            "speed_1000x",
            "memory_1000x",
        ] {
            assert_eq!(r[2][k], false);
        }
    }
    Ok(())
}

fn fixture() -> Graph {
    let [r, t, h, v, z, p] = ["a", "b", "c", "d", "e", "f"].map(|s| s.repeat(64));
    let data = json!([
        [
            NAMES[1],
            "train",
            "batch",
            [[1, 2, 1, 2]],
            [1, 3],
            [3, 2, 4],
            [70, 42, 90, 11],
            1
        ],
        [NAMES[1], "train", "bindings", r, t, h, v, z],
        [
            NAMES[2],
            "train",
            "batch",
            [[1, 2, 1, 2]],
            [1, 3],
            [3, 2, 4],
            [70, 40, 90, 11],
            2
        ],
        [NAMES[2], "train", "bindings", r, p, h, v, p],
        [
            NAMES[2],
            "scope",
            ["WTN.snapshot", 130],
            0,
            0,
            0,
            "prepared_requests"
        ],
        [NAMES[2], "proof", "program", p],
        [
            NAMES[3],
            "train",
            "source_B_rows_positions",
            [70, 2, 4],
            "prepared_B",
            40,
            "reply_B",
            90
        ],
        [
            NAMES[3],
            "train",
            "source_revision_seal_reply_receipt",
            h,
            r,
            p,
            v,
            p
        ],
        [NAMES[3], "scope", ["WTN.snapshot", 138], "identical_stdin"],
        [NAMES[3], "proof", "ingest", p]
    ]);
    Graph {
        ledger: Some(data),
        ..Default::default()
    }
}

#[test]
fn bind_ledger_stdin_reply_and_seal_but_exclude_compile_time() -> Result<()> {
    let mut g = fixture();
    let key = identity(&g, 2, "train")?;
    let raw = identity(&g, 3, "train")?;
    g.ledger.as_mut().unwrap()[2][7] = 999.into();
    assert_eq!(identity(&g, 2, "train")?, key);
    assert_eq!(identity(&g, 3, "train")?, raw);
    for (i, path) in [
        (2, "/0/3"),
        (2, "/2/6/1"),
        (2, "/3/3"),
        (2, "/4/6"),
        (3, "/6/7"),
        (3, "/7/3"),
        (3, "/7/4"),
        (3, "/7/5"),
        (3, "/7/6"),
        (3, "/7/7"),
        (3, "/8/3"),
    ] {
        let mut g = fixture();
        *g.ledger.as_mut().unwrap().pointer_mut(path).unwrap() = json!("8".repeat(64));
        assert!(identity(&g, i, "train").is_err(), "{path}");
    }
    Ok(())
}

#[test]
fn version_requires_both_graphs_all_markers_and_read_support() -> Result<()> {
    let mut a = Graph::default();
    let mut b = Graph::default();
    assert!(!enabled([&a, &b], true)?);
    for k in [FILE, TEST, MODEL] {
        a.data.files.insert(k.into());
        assert!(enabled([&a, &b], true).is_err());
        b.data.files.insert(k.into());
    }
    assert!(enabled([&a, &b], true)?);
    assert!(enabled([&a, &b], false).is_err());
    Ok(())
}
