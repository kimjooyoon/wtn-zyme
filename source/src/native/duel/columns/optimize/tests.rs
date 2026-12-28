use super::*;

fn metrics(wobble: u64) -> Value {
    let rows: Vec<_> = (0..31u64)
        .map(|i| {
            [
                i,
                i % 2,
                10000,
                4096,
                5000 + if i == 30 { wobble } else { 0 },
                2048,
            ]
        })
        .collect();
    choice::assess(&rows).unwrap()
}

fn source(id: &str, measured: u64) -> (Value, Value, Value) {
    (
        json!([id, "test", 0, [1, 1, 0], 1, [1050, 1000, 256], [], measured]),
        json!([
            id,
            0,
            [0, 0, 1],
            [1000, 500, 256],
            ["x", "y", "f".repeat(64)],
            2
        ]),
        json!([[[999, 255, 700, 450]], [[499, 255, 600, 300]]]),
    )
}

#[test]
fn strict_target_outcome_and_per_page_costs_survive_a_faster_arm() -> Result<()> {
    let (s, h, mem) = source("wtn-zyme#crash_replay.missing_reply_resolution", 0);
    assert_eq!(guard(&s, &h, &mem, None, 0)?, Some("unchanged"));
    let ok = metrics(150);
    assert_eq!(guard(&s, &h, &mem, Some(&ok), 0)?, None);
    assert_eq!(
        guard(&s, &h, &mem, Some(&metrics(151)), 0)?,
        Some("inconclusive")
    );
    let mut bad = s.clone();
    bad[7] = json!(1);
    assert_eq!(guard(&bad, &h, &mem, Some(&ok), 0)?, Some("threshold"));
    let mut peak = mem.clone();
    peak[1][0][2] = json!(701);
    assert_eq!(guard(&s, &h, &peak, Some(&ok), 0)?, Some("page_heap"));
    peak[1][0][2] = json!(601);
    peak[1][0][3] = json!(451);
    assert_eq!(guard(&s, &h, &peak, Some(&ok), 0)?, Some("page_retained"));
    let (s, h, mem) = source("wtn-zyme#evidence_recheck.evidence_fetch_batch", 0);
    assert_eq!(guard(&s, &h, &mem, Some(&ok), 0)?, Some("no_benefit"));
    Ok(())
}

#[test]
fn wrong_digest_wrong_order_or_missing_trial_does_not_replay() -> Result<()> {
    let pairs: Vec<_> = (0..31u64)
        .map(|i| [i, i % 2, 10000, 4096, 5000, 2048])
        .collect();
    let mut v = json!([
        null,
        null,
        [],
        null,
        [null, [], []],
        [null, []],
        null,
        null,
        null,
        [null, vec![1000; 128]]
    ]);
    for (i, id) in super::super::ids(true, true, true, true).enumerate() {
        let (mut first, h, mem) = source(id, plan::catalog().items[id].check.2);
        first[6] = json!(["x", "y", "f".repeat(64)]);
        v[2].as_array_mut().unwrap().push(json!([first, null]));
        v[4][1].as_array_mut().unwrap().push(h.clone());
        v[4][2].as_array_mut().unwrap().push(json!([i, pairs]));
        v[5][1].as_array_mut().unwrap().push(mem.clone());
    }
    let r = decide(&v)?;
    let digest = seal(&r)?;
    v.as_array_mut().unwrap().push(digest);
    let summary = pages(&v)?;
    let selected = summary[0][2]["selected"].as_u64().unwrap();
    assert!((1..90).contains(&selected));
    assert!(summary[0][2]["fallback"]["no_benefit"].as_u64().unwrap() > 0);
    for (path, value) in [
        ("/10/0", json!("x")),
        ("/4/1/1/0", v[4][1][0][0].clone()),
        ("/10/1", json!("y")),
        ("/4/2/3/0", json!(0)),
        ("/4/2/4/1/7/1", json!(0)),
        ("/2/5/0/6/0", json!("z")),
        ("/5/1/2/1/0/2", json!(1400)),
        ("/4/2/6/1/25/4", json!(7000)),
    ] {
        let mut bad = v.clone();
        *bad.pointer_mut(path).ok_or("test_path")? = value;
        assert!(pages(&bad).is_err(), "{path}");
    }
    v[4][2].as_array_mut().unwrap().pop();
    assert!(pages(&v).is_err());
    Ok(())
}
