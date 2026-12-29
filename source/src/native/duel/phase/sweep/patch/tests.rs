use super::*;

fn record() -> Result<(Value, Value)> {
    let rows: Vec<Row> = (0..PAIRS as u64)
        .map(|k| [k, k % 2, 10000, 5000, 1000, 2000])
        .collect();
    let binding = |i| -> Result<Value> { Ok(json!([verify(i)?.0, [3, 31, 64], rows])) };
    Ok((
        json!([header(), [binding(0)?, binding(1)?], "c".repeat(64)]),
        json!([
            program::header(),
            [[program::identity(0)?], [program::identity(1)?]]
        ]),
    ))
}

#[test]
fn every_cost_has_one_unchanged_scope() -> Result<()> {
    let (raw, mut program) = record()?;
    let verify = |case: &Value| replay(case, &raw[2], Some(&program));
    let pages = verify(&raw)?;
    assert_eq!(pages.len(), 12);
    assert_eq!(pages[11][2]["selected"], 134);
    assert_eq!(pages[11][2]["speed_1000x"], false);
    assert!(
        pages
            .iter()
            .all(|p| serde_json::to_vec(p).unwrap().len() <= 512)
    );
    for ptr in [
        "/0/4",
        "/2",
        "/1/0/0/0",
        "/1/1/0/1",
        "/1/0/1/2",
        "/1/1/2/1/1",
        "/1/0/2/2/3",
        "/1/1/2/1/4",
    ] {
        let mut bad = raw.clone();
        *bad.pointer_mut(ptr).unwrap() = json!(0);
        assert_ne!(bad, raw, "{ptr}");
        assert!(verify(&bad).is_err(), "{ptr}");
    }
    let mut bad = raw.clone();
    bad[1][0][2].as_array_mut().unwrap().pop();
    assert!(verify(&bad).is_err());
    program[1][1][0] = program[1][0][0].clone();
    assert!(replay(&raw, &raw[2], Some(&program)).is_err());
    Ok(())
}

#[test]
fn graph_choice_is_a_scoped_pure_call() -> Result<()> {
    let (raw, program) = record()?;
    let pin = "ff".repeat(32);
    let mut a = Agent::open(None).map_err(|_| "agent")?;
    let old = prior(0, &json!(batch::spec(0)?))?;
    let first=a.tool(&json!({"call":"task","args":["run","phase_read_patch",[old,[],"4c".repeat(32),4096]],"remaining":4096,"tokens":512}));
    let args = [first["ref"].clone(), json!(0), json!(pin), json!(8192)];
    let check = |candidate: &Value, stage: &str, name: &str| -> Result<Value> {
        let epoch = "3f".repeat(32);
        let mut ledger = vec![json!(["source", [epoch, 52, 1]])];
        ledger.extend(replay(candidate, &raw[2], Some(&program))?);
        let gate = json!({"graph":epoch,"verified":[],"ledger":ledger});
        let digest = crate::hash(&serde_json::to_vec(&gate)?);
        let mut g = crate::Graph {
            epoch: epoch.clone(),
            ..Default::default()
        };
        let q = json!([
            "work",
            ["phase_rebind", args[0], args[1], args[2], args[3]],
            1024
        ]);
        assert!(g.ask(&q).is_none());
        crate::gate::bind_review(&mut g, &gate, &digest)?;
        assert_ne!(g.epoch, epoch);
        assert!(crate::gate::bind_review(&mut g, &gate, &digest).is_err());
        let reply = g.ask(&q).ok_or("reviewed_rebind")?;
        let rows = &reply[3];
        assert_eq!(rows[0], ledger[0]);
        assert_eq!(rows[1][2], stage);
        assert_eq!(rows[1][3]["args"][1], name);
        assert_eq!(rows[1][4], usize::from(name == "phase_read_min"));
        for (k, v) in [
            (0, json!(0)),
            (1, json!(32)),
            (2, json!("FF".repeat(32))),
            (3, json!(1048577)),
        ] {
            let mut bad = args.clone();
            bad[k] = v;
            assert!(rebind(&g, &bad).is_none());
        }
        let mut swapped = crate::Graph {
            epoch: "9a".repeat(32),
            ..Default::default()
        };
        assert!(crate::gate::bind_review(&mut swapped, &gate, &digest).is_err());
        let mut mixed = gate.clone();
        mixed["graph"] = json!(swapped.epoch);
        assert!(crate::gate::bind_review(&mut swapped, &mixed, &digest).is_err());
        assert!(
            swapped.review.is_none() && swapped.ledger.is_none() && swapped.data.nodes.is_empty()
        );
        g.epoch = crate::hash(format!("{}:{}", g.epoch, "1d".repeat(32)).as_bytes());
        let latest = g.ask(&q).ok_or("report_rebind")?;
        assert_ne!(latest[0], reply[0]);
        assert_eq!(latest[3], reply[3]);
        g.ledger.as_mut().unwrap()[0][1][0] = json!("fe".repeat(32));
        assert!(g.ask(&q).is_none());
        g.ledger.as_mut().unwrap()[0] = ledger[0].clone();
        g.ledger.as_mut().unwrap()[12][2]["selected"] = json!(999);
        assert!(rebind(&g, &args).is_none());
        Ok(rows[1][3].clone())
    };
    for (which, stage, name) in [
        (None, "validated", "phase_read_patch"),
        (Some(0), "train", "phase_read_min"),
        (Some(1), "holdout", "phase_read_min"),
    ] {
        let mut trial = raw.clone();
        if let Some(i) = which {
            trial[1][i][2][27][4] = json!(10000)
        }
        let mut call = check(&trial, stage, name)?;
        call["remaining"] = json!(4096);
        call["tokens"] = json!(512);
        let answer = a.tool(&call);
        let expected = a
            .request(&json!([64, 130, pin, batch::spec(0)?, 8192]))
            .map_err(|_| "baseline")?;
        assert_eq!(
            answer["data"].as_array().unwrap().last().unwrap(),
            &expected
        );
        assert_eq!(expected[6], false);
    }
    Ok(())
}
