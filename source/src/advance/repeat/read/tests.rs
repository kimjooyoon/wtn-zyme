use super::*;
use crate::plan::MIN_PAIRS;

const GOOD: [u64; 6] = [1_000_000, 1_000_000, 2000, 2000, 999, 999];

fn data([t, m, a, b, x, y]: [u64; 6]) -> [Pair; 2] {
    [[t, m], [a, b]].map(|[u, v]| {
        std::array::from_fn(|j| {
            let j = j as u64;
            std::array::from_fn(|i| [i as u64, (i % 2) as u64, u + j, v + j, x + j, y + j])
        })
    })
}

fn fresh() -> [Card; 2] {
    [112, 125].map(|op| Card {
        arm: [true; 2],
        op: Some(op),
        ..Default::default()
    })
}

fn combined(holdout: [u64; 6]) -> Result<[Card; 2]> {
    let mut cards = fresh();
    for (i, values) in [GOOD, holdout].into_iter().enumerate() {
        let [a, b] = data(values);
        observe(&mut cards, QUERIES[0], i, i.to_string(), &a, &b)?;
    }
    Ok(cards)
}

#[test]
fn same_candidate_two_controls_and_exact_wtn_only_credit() -> Result<()> {
    let [a, b] = combined(GOOD)?;
    assert_eq!(pick(&a, &b), Some(125));
    assert_eq!(a.thousand(), [false, false]);
    assert_eq!(b.thousand(), [true, true]);
    assert_eq!(b.costs.len(), 4);
    assert_eq!(a.costs.len(), 2);
    let mut altered = GOOD;
    altered[0] -= 1;
    let [a, b] = combined(altered)?;
    assert_eq!(pick(&a, &b), Some(125));
    assert_eq!(b.thousand(), [false, true]);
    Ok(())
}

#[test]
fn holdout_can_veto_either_or_both_and_never_implies_authority() -> Result<()> {
    for (values, expected) in [
        ([1_000_000, 1_000_000, 2000, 998, 999, 999], Some(112)),
        ([1_000_000, 1_000_000, 1000, 1000, 969, 969], Some(112)),
        ([1_000_000, 1_000_000, 1_000_001, 2000, 999, 999], Some(125)),
        ([1_000_000, 1_000_000, 1_000_001, 2000, 999, 2001], None),
    ] {
        let [a, b] = combined(values)?;
        assert_eq!(pick(&a, &b), expected);
        if expected != Some(125) {
            assert_eq!(b.thousand(), [false; 2]);
        }
    }
    Ok(())
}

#[test]
fn crossed_sample_replayed_series_and_last_pair_do_not_certify() -> Result<()> {
    let [a, b] = data(GOOD);
    for k in [0, 1, 4, 5] {
        let mut wrong = b;
        wrong[1][MIN_PAIRS - 1][k] += 1;
        assert!(original(&a, &wrong).is_err());
    }
    for k in 0..6 {
        let mut wrong = b;
        wrong[1][MIN_PAIRS - 2][k] = 0;
        assert_ne!(wrong, b);
        assert!(observe(&mut fresh(), QUERIES[0], 0, "a".into(), &a, &wrong).is_err());
    }
    let mut cards = fresh();
    observe(
        &mut cards,
        QUERIES[0],
        0,
        "k".into(),
        &[a[0]; 2],
        &[b[0]; 2],
    )?;
    for c in &cards {
        assert_eq!(c.reason(), Some("identical_series"))
    }
    let mut cards = fresh();
    let mut a = a;
    let mut b = b;
    for pair in [&mut a, &mut b] {
        pair[1][MIN_PAIRS - 1][4] = 1029;
    }
    observe(&mut cards, QUERIES[0], 0, "k".into(), &a, &b)?;
    assert_eq!(cards[1].reason(), Some("candidate_elapsed_ns_spread"));
    assert_eq!(pick(&cards[0], &cards[1]), Some(112));
    Ok(())
}

#[test]
fn image_mismatch_keeps_windows_without_cross_run_arithmetic() -> Result<()> {
    let [wtn, prior] = data(GOOD);
    let mut cards = fresh();
    let g = Graph::default();
    for c in &mut cards {
        c.guard(
            [&g, &g],
            &Compared::default(),
            "ledger",
            &id(QUERIES[0], c.op.unwrap()),
        )?;
        assert_eq!(
            c.inputs.entry(),
            json!(["host", "recipe", "meter", "wtn", "bridge"])
        );
        c.blocked = Some("bridge_binary_mismatch".into());
    }
    observe(&mut cards, QUERIES[0], 0, "k".into(), &wtn, &prior)?;
    assert_eq!(pick(&cards[0], &cards[1]), None);
    for c in cards {
        assert!(c.costs.is_empty() && !c.strata.is_empty());
        assert_eq!(c.thousand(), [false; 2]);
    }
    Ok(())
}

fn fixture(name: &str, slot: usize) -> Graph {
    let part = PARTS[slot % 2];
    let ([a, b], tag) = keys(name, part);
    let digest = "a".repeat(64);
    let other = "b".repeat(64);
    Graph {
        ledger: Some(json!([
            ["phase", "summary", "WTN", 112],
            ["phase", name, part, slot, digest, [9, 6, 8]],
            ["phase", name, part, "elapsed_ns", [], [], 10],
            [a, "scope", "WTN", 125],
            [b, "scope", 112, 125],
            [a, tag, [9, 6], 4, digest, other],
            [b, tag, [9, 6], 4, digest, other]
        ])),
        ..Default::default()
    }
}

#[test]
fn strict_work_identity_excludes_cost_but_binds_shape_order_and_both_plans() -> Result<()> {
    for slot in 0..6 {
        let name = QUERIES[slot / 2];
        let part = PARTS[slot % 2];
        let mut g = fixture(name, slot);
        let key = identity(&g, name, part, slot)?;
        assert!(identity(&g, name, part, slot + 1).is_err());
        g.ledger.as_mut().unwrap()[1][5][2] = 888.into();
        assert_eq!(key, identity(&g, name, part, slot)?);
        g.ledger.as_mut().unwrap()[3][2] = "other".into();
        assert_ne!(key, identity(&g, name, part, slot)?);
        for (i, j) in [(1, 4), (5, 2), (5, 3), (6, 4), (6, 5)] {
            let mut g = fixture(name, slot);
            g.ledger.as_mut().unwrap()[i][j] = Value::Null;
            assert!(identity(&g, name, part, slot).is_err());
        }
        let items = g.ledger.as_mut().unwrap().as_array_mut().unwrap();
        items.push(items[5].clone());
        assert!(identity(&g, name, part, slot).is_err());
    }
    Ok(())
}

#[test]
fn discovery_masks_a_single_route_on_replicated_reads_only() -> Result<()> {
    let mut g = Graph::default();
    let mut index = Index {
        epoch: String::new(),
        images: Compared::default(),
        proof: json!([]),
        series: Default::default(),
    };
    let query = super::super::query;
    let args = [json!("read"), json!(QUERIES[0])];
    assert_eq!(query(&g, &args).unwrap()[0][1], "two_runs_required");
    assert_eq!(index.read(&[]).unwrap()[0][1], "read_evidence_missing");
    for arg in [json!("unknown"), json!("phases.125"), json!(null)] {
        assert!(index.read(std::slice::from_ref(&arg)).is_none());
        assert!(query(&g, &[json!("read"), arg]).is_none());
    }
    for name in QUERIES {
        let [a, mut b] = combined(GOOD)?;
        b.blocked = Some("recipe_mismatch".into());
        index.series[2].insert(id(name, 112), a);
        index.series[2].insert(id(name, 125), b);
    }
    let mut rows = [
        json!(["phase", QUERIES[1], "route", {}]),
        json!(["phase_reduce","route",{"selected":125}]),
        json!(["phase_ranges_index",QUERIES[2],"route",{"selected":125}]),
        json!(["phase_ranges", "scope", [112, 125]]),
    ];
    index.read_routes(&mut rows).unwrap();
    assert_eq!(rows[0][3]["selected"], 112);
    for r in [&rows[1][2], &rows[2][3]] {
        assert_eq!(r["selected"], Value::Null);
        assert_eq!(r["fallback"], 112);
        assert_eq!(r["decision"], "recipe_mismatch");
        assert_eq!(r["authority"], json!([]));
        for k in [
            "retry",
            "dispatch",
            "promote",
            "speed_1000x",
            "memory_1000x",
        ] {
            assert_eq!(r[k], false)
        }
    }
    assert_eq!(rows[3], json!(["phase_ranges", "scope", [112, 125]]));
    g.replica = Some(Box::new(index));
    assert_eq!(query(&g, &args).unwrap()[1][2], 112);
    assert_eq!(query(&g, &args[..1]).unwrap()[4][1], 112);
    Ok(())
}

#[test]
fn version_markers_are_atomic() -> Result<()> {
    let mut g = Graph::default();
    let mut h = Graph::default();
    assert!(!enabled([&g, &h])?);
    for path in [FILE, TEST, MODEL] {
        g.data.files.insert(path.into());
        assert!(enabled([&g, &h]).is_err());
        h.data.files.insert(path.into());
    }
    assert!(enabled([&g, &h])?);
    Ok(())
}
