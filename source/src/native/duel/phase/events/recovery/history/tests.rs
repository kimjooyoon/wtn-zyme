use super::*;
#[test]
fn prefix_costs_include_each_process_and_reject_partial_mislabeled_samples() -> Result<()> {
    let samples = (0..PAIRS)
        .map(|i| json!([i, i % 2, [[17, 83], [23, 45], [13, 71]], [5, 41]]))
        .collect::<Vec<_>>();
    let raw = json!(samples);
    let rows = aggregate(&raw, 3)?;
    assert_eq!(rows[30], [30, 0, 53, 83, 5, 41]);
    assert!(aggregate(&raw, 2).is_err());
    assert!(aggregate(&raw, 4).is_err());
    assert!(choice::assess(&rows).unwrap()["eligible"] == true);
    for (pointer, bad) in [
        ("/0/0", json!(1)),
        ("/1/1", json!(0)),
        ("/0/2/1/0", json!(u64::MAX)),
        ("/0/2/1/1", json!(0)),
        ("/15/3/1", json!(0)),
        ("/8/2", json!([])),
        ("/5/3", json!([1])),
    ] {
        let mut v = raw.clone();
        *v.pointer_mut(pointer).unwrap() = bad;
        assert!(aggregate(&v, 3).is_err(), "{pointer}");
    }
    assert!(aggregate(&json!(&samples[1..]), 3).is_err());
    let mut noisy = raw;
    noisy[13][3][1] = json!(84);
    assert!(choice::assess(&aggregate(&noisy, 3)?).unwrap()["eligible"] == false);
    Ok(())
}

#[test]
fn replay_design_covers_every_accepted_window_and_cost_is_not_identity() -> Result<()> {
    let (_, a) = corpus::controls(None)?;
    let mut layouts = vec![];
    let mut count = 0;
    for c in &a.0 {
        let t = Trial::new(c)?;
        count += t.ends.len();
        assert_eq!(t.ends.len(), c.singles.len());
        assert_eq!(t.ends.last(), Some(&c.ledger.len()));
        assert!(t.ends.windows(2).all(|w| w[0] < w[1]));
        layouts.push(json!([t.spec(), 45, hash(b"sample"), t.prep]));
    }
    assert_eq!((layouts.len(), count), (6, 48));
    let digest = seal(&layouts)?;
    layouts[3][3] = json!(2);
    assert_eq!(digest, seal(&layouts)?);
    layouts[0][2] = json!(hash(b"other"));
    assert_ne!(digest, seal(&layouts)?);
    assert!(replay(&a, &json!([hash(PROOF.1), layouts, [null, null]])).is_err());
    Ok(())
}
