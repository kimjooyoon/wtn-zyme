use super::*;

fn sample(ns: u64, peak: u64) -> Vec<Row> {
    (0..PAIRS as u64)
        .map(|i| [i, i % 2, 20_000, 10_000, ns, peak])
        .collect()
}

fn base() -> Vec<Value> {
    [880, 370, 694, 641, 930, 455, 674, 708]
        .map(|t| choice::assess(&sample(t, 400)).unwrap())
        .to_vec()
}

fn fixture(index: usize) -> Result<Value> {
    let mut pairs = Vec::new();
    for subject in SUBJECTS {
        let t = Task::new(subject)?;
        pairs.push((receipt::identity(&t, VARIANTS[index]), sample(20, 10)));
    }
    Ok(json!(pairs))
}

#[test]
fn no_probe_for_a_single_regression_or_no_gain_in_holdout() -> Result<()> {
    let mut m = base();
    for (ns, mem) in [(100, 10_001), (20_001, 1), (19_400, 9_700)] {
        m[5] = choice::assess(&sample(ns, mem)).unwrap();
        let rows = report(&m, &Value::Null, 0)?;
        assert_eq!(rows[0][3]["decision"], "screen_holdout");
        assert_eq!(rows[0][3]["probe"], 72);
        assert_eq!(rows[0][3]["spent_pairs"], 0);
        assert!(report(&m, &fixture(0)?, 0).is_err());
        assert!(screen(&m, 1)?.spend);
    }
    let mut spike = sample(400, 333);
    spike[30][4] = 20_001;
    m[0] = choice::assess(&spike).unwrap();
    m[1] = m[0].clone();
    assert!(screen(&m, 0)?.candidate.is_none());
    assert_eq!(report(&m, &Value::Null, 0)?[0][3]["probe"], Value::Null);
    Ok(())
}

#[test]
fn rank_is_stable_then_latency_then_memory_then_mode_without_refitting() -> Result<()> {
    let mut m = base();
    let mut spike = sample(100, 100);
    spike[0][4] += 4;
    m[0] = choice::assess(&spike).unwrap();
    assert_eq!(screen(&m, 0)?.candidate, Some(1));
    m[0] = choice::assess(&sample(370, 401)).unwrap();
    assert_eq!(screen(&m, 0)?.candidate, Some(1));
    m[0] = m[1].clone();
    assert_eq!(screen(&m, 0)?.candidate, Some(0));
    m[4] = choice::assess(&sample(20_001, 50)).unwrap();
    assert!(!screen(&m, 0)?.spend);
    assert_eq!(screen(&m, 0)?.candidate, Some(0));
    Ok(())
}

#[test]
fn probes_are_never_acceptance_and_both_large_subjects_are_required() -> Result<()> {
    let mut m = base();
    let mut raw = fixture(3)?;
    let strict = report(&m, &raw, 1)?;
    assert_eq!(strict[0][3]["selected"], 73);
    assert_eq!(strict[0][3]["1000x"], json!([false, false]));
    assert_eq!(strict[0][3]["dispatch"], false);
    assert_eq!(strict[1][4], 18432);
    assert_eq!(strict[2][4], 24576);
    for i in [2, 3, 6, 7] {
        m[i] = choice::assess(&sample(20, 10)).unwrap();
    }
    m[2] = choice::assess(&sample(21, 10)).unwrap();
    assert_eq!(report(&m, &raw, 1)?[0][3]["1000x"], json!([true, true]));
    for i in 0..2 {
        for col in 2..6 {
            let mut skew = raw.clone();
            skew[i][1][30][col] = (raw[i][1][30][col].as_u64().unwrap() * 2).into();
            let r = report(&m, &skew, 1)?;
            assert!(r[0][3]["selected"].is_null());
            assert_eq!(r[0][3]["1000x"], json!([false, false]));
        }
    }
    let mut spike = sample(20, 10);
    spike[30][2] = 20_601;
    m[7] = choice::assess(&spike).unwrap();
    let r = report(&m, &raw, 1)?;
    assert_eq!(r[0][3]["decision"], "base_unstable");
    assert_eq!(r[0][3]["stable_gain"], json!([true, false, true, true]));
    assert_eq!(r[0][3]["selected"], Value::Null);
    assert!(report(&m, &Value::Null, 1).is_err());
    raw.as_array_mut().unwrap().swap(0, 1);
    assert!(report(&m, &raw, 1).is_err());
    Ok(())
}

#[test]
fn bound_pairs_and_cost_pages_do_not_expand_other_queries() -> Result<()> {
    let m = base();
    let v = json!([null, [11, 22, 33, 44, 55], [fixture(1)?, fixture(3)?]]);
    let p = replay(&v, &m, 0)?;
    assert!(replay(&v, &m, 1).is_err());
    let mut rows = vec![
        json!(["source"]),
        json!(["pins"]),
        json!(["review"]),
        json!(["gather"]),
    ];
    let mut g = crate::Graph {
        ledger: Some(json!(rows)),
        ..Default::default()
    };
    assert_eq!(g.work_rows(&json!("scale")).unwrap()[0][0], "hold");
    rows.extend(p.clone());
    g.ledger = Some(json!(rows));
    let page = g.work_rows(&json!("scale")).unwrap();
    assert_eq!(page[2..], p);
    assert!(serde_json::to_vec(&page)?.len() < 3500);
    assert_eq!(g.work_rows(&json!("ledger")).unwrap(), rows[..3]);
    assert_eq!(g.work_rows(&json!("gather")).unwrap()[2], rows[3]);
    for (path, value) in [
        ("/1/4", json!(0)),
        ("/2/0/0/0/0", json!(70)),
        ("/2/0/0/0/5", json!("f".repeat(64))),
        ("/2/1/1/1/30/0", json!(0)),
        ("/2/1/0/1/5/1", json!(0)),
        ("/2/1/0/1/9/5", json!(0)),
    ] {
        let mut bad = v.clone();
        *bad.pointer_mut(path).unwrap() = value;
        assert!(replay(&bad, &m, 0).is_err(), "{path}");
    }
    Ok(())
}
