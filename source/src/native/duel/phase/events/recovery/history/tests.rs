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
        let t = Trial::new(c, FULL, 0)?;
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
    assert!(replay(FULL, &a, &json!([hash(PROOF.1), layouts, [null, null]])).is_err());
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
        let t = Trial::new(c, FULL, 0)?;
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

#[test]
fn selected_witnesses_use_exact_preimages_and_never_inherit_full_timings() -> Result<()> {
    let (_, audit) = corpus::controls(None)?;
    let mut g = crate::Graph::default();
    let mut ledger = vec![json!(["source", 1])];
    let mut partial = vec![];
    let mut complete = vec![];
    for (i, c) in audit.0.iter().enumerate() {
        let all = Trial::new(c, FULL, i)?;
        let selected = Trial::new(c, PICK, i)?;
        let a = all.spec();
        let b = selected.spec();
        assert_eq!(a[0], b[0]);
        assert_ne!(a[1], b[1]);
        assert_ne!(a[3], b[3]);
        assert_eq!(a[1], b[5][0]);
        let ids = b[5][1].as_array().unwrap();
        assert!(ids.len() < all.ends.len());
        assert_eq!(
            selected.ends,
            ids.iter()
                .map(|x| all.ends[x.as_u64().unwrap() as usize])
                .collect::<Vec<_>>()
        );
        let sizes = &b[5][2];
        assert!(sizes[1].as_u64().unwrap() < sizes[0].as_u64().unwrap());
        assert_eq!(sizes[3], a[4][4]);
        assert_eq!(
            b[4][4],
            sizes[2].as_u64().unwrap() + sizes[3].as_u64().unwrap()
        );
        ledger.push(json!([KEY, "case", i, a[1]]));
        ledger.push(json!([
            PICK.key,
            "case",
            i,
            b[1],
            b[4],
            53,
            hash(b"synthetic"),
            1,
            b[5]
        ]));
        complete.push(json!([a]));
        partial.push(json!([b]));
    }
    let mut full = vec![];
    let mut picks = vec![];
    let mut committed = vec![];
    let mut recovery = vec![];
    for (id, part) in TRIALS.into_iter().zip(PARTS) {
        let n = audit.0[id].singles.len();
        let samples = |size| {
            (0..PAIRS)
                .map(|i| json!([i, i % 2, vec![[20, 42]; size], [10, 25]]))
                .collect::<Vec<_>>()
        };
        full.push(json!([id, samples(n)]));
        picks.push(json!([id, samples(2)]));
        committed.push(json!([
            id,
            0,
            (0..PAIRS)
                .map(|i| json!([i, i % 2, [[1, 2], [3, 4], [5, 6]]]))
                .collect::<Vec<_>>()
        ]));
        recovery.push(json!([
            id,
            (0..PAIRS)
                .map(|i| json!([i, i % 2, 1, 2, 3, 4]))
                .collect::<Vec<_>>()
        ]));
        for name in [KEY, PICK.key] {
            ledger.push(json!([name, part, id, "ptr"]));
        }
    }
    let mut fixture =
        json!({"phase":[0,0,0,[0,0,committed,[0,0,recovery],[0,complete,full],[0,partial,picks]]]});
    let index = crate::native::duel::columns::samples::Index::build;
    g.paired = index(&fixture)?;
    g.ledger = Some(json!(ledger));
    crate::native::duel::link_ledger(&mut g, "run");
    for i in 0..6 {
        let key = &partial[i][0][1];
        let look = |name: &str, k: &Value| g.work_rows(&json!([name, k])).unwrap();
        assert_eq!(look(KEY, key)[0][0], "hold");
        assert_eq!(look(PICK.key, &complete[i][0][1])[0][0], "hold");
        let result = look(PICK.key, key);
        assert_eq!(result[1][3], *key);
        if let Some(part) = partition(i) {
            let point = g.work_rows(&json!(["pairs", PICK.key, part, 0])).unwrap();
            assert_eq!(point[3][2], 40);
            assert_eq!(result[2], json!(["work", ["pairs", PICK.key, part]]));
        } else {
            assert_eq!(result[2], json!(["hold", "untimed", PICK.key]));
        }
    }
    fixture["phase"][3][5][2] = json!(full);
    assert!(index(&fixture).is_err());
    Ok(())
}
