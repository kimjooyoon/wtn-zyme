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

#[test]
fn ticket_lookup_never_assigns_another_cases_timings() -> Result<()> {
    let mut g = crate::Graph::default();
    let (_, audit) = corpus::controls(None)?;
    let lookup = |g: &crate::Graph, i: usize| g.work_rows(&json!([KEY, audit.0[i].joined.key]));
    let hold = vec![json!(["hold", "unmeasured", KEY])];
    assert_eq!(lookup(&g, 0).unwrap(), hold);
    let mut ledger = vec![json!(["source", 1])];
    let mut layouts = vec![];
    for (i, c) in audit.0.iter().enumerate() {
        let t = Trial::new(c)?;
        let spec = t.spec();
        ledger.push(json!([
            KEY,
            "case",
            i,
            c.joined.key,
            spec[4],
            1024,
            hash(b"rows"),
            t.prep
        ]));
        layouts.push(json!([spec]));
    }
    let mut pointers = vec![];
    let mut cost = vec![];
    let mut cut = vec![];
    for (id, part) in TRIALS.into_iter().zip(PARTS) {
        let n = audit.0[id].singles.len();
        let mut observations = vec![];
        let mut committed = vec![];
        let mut recovery = vec![];
        for i in 0..PAIRS {
            observations.push(json!([i, i % 2, vec![[1, 2]; n], [3, 4]]));
            committed.push(json!([i, i % 2, [[1, 2], [2, 3], [3, 4]]]));
            recovery.push(json!([i, i % 2, 1, 2, 3, 4]));
        }
        pointers.push(json!([id, observations]));
        cost.push(json!([id, 0, committed]));
        cut.push(json!([id, recovery]));
        ledger.push(json!([KEY, part, id, "ptr"]));
    }
    let fixture = json!({"phase":[0,0,0,[0,0,cost,[0,0,cut],[0,layouts,pointers]]]});
    g.ledger = Some(json!(ledger));
    assert!(lookup(&g, 0).is_none());
    g.paired = crate::native::duel::columns::samples::Index::build(&fixture)?;
    crate::native::duel::link_ledger(&mut g, "run");
    for (i, c) in audit.0.iter().enumerate() {
        let rows = lookup(&g, i).unwrap();
        assert_eq!(&rows[..2], &[ledger[0].clone(), ledger[i + 1].clone()]);
        let marked =
            g.data
                .edges
                .contains(&(c.joined.key.clone(), "measured_by".into(), FILE.into()));
        match i {
            0 | 5 => {
                assert!(marked);
                let name = if i == 0 { "train" } else { "holdout" };
                assert_eq!(rows[2], json!(["work", ["pairs", KEY, name]]));
                let point = g.work_rows(&json!(["pairs", KEY, name, 0])).unwrap();
                assert_eq!(point[3][2], c.singles.len());
            }
            _ => {
                assert!(!marked);
                assert_eq!(rows[2], json!(["hold", "untimed", KEY]));
            }
        }
    }
    assert_eq!(g.work_rows(&json!([KEY, hash(b"other")])).unwrap(), hold);
    for arg in [
        json!([KEY, ""]),
        json!([KEY, "A".repeat(64)]),
        json!([KEY, 0]),
        json!([KEY, audit.0[0].joined.key, 1]),
    ] {
        assert!(g.work_rows(&arg).is_none());
    }
    ledger.pop();
    g.ledger = Some(json!(ledger));
    assert!(lookup(&g, 5).is_none());
    ledger.push(ledger[1].clone());
    g.ledger = Some(json!(ledger));
    assert!(lookup(&g, 0).is_none());
    Ok(())
}
