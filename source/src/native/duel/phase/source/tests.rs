use super::*;
#[test]
fn approved_source_measurements_are_bound_to_the_same_wtn_job_and_order() -> Result<()> {
    let mut before = vec![];
    let mut entries = vec![];
    let pairs: Vec<Row> = (0..PAIRS)
        .map(|i| [i as u64, (i % 2) as u64, 600, 300, 100, 100])
        .collect();
    for i in 0..6 {
        let p = Prepared::new(1 << (i / 2), i % 2)?;
        before.push(json!([hash(&serde_json::to_vec(&p.id)?), 11, pairs]));
        let mut t = Trial::new(&p.task)?;
        t.samples = vec![[120, 120]; PAIRS + WARM];
        entries.push(t.finish(&p, &pairs)?);
    }
    for i in 0..2 {
        entries.push(json!([identity(&mixed(i)?)?, 140, pairs]));
    }
    let raw = json!([header(), entries]);
    let valid = replay(&raw, &before)?;
    assert_eq!(
        valid
            .iter()
            .filter(|p| p[2] == "route" && p[3]["selected"] == 140 && p[3]["dispatch"] == false)
            .count(),
        4
    );
    for path in [
        "/0/0",
        "/1/0/0/1",
        "/1/0/0/2",
        "/1/1/0/5",
        "/1/1/0/7",
        "/1/2/1",
        "/1/3/2/1/2",
        "/1/4/2/0/1",
        "/1/5/2/3/3",
        "/1/6/0/3",
        "/1/7/0/0/2",
        "/1/7/2/0/0",
    ] {
        let mut changed = raw.clone();
        *changed.pointer_mut(path).unwrap() = json!(777);
        assert!(replay(&changed, &before).is_err(), "{path}");
    }
    let mut regressed = raw.clone();
    regressed[1][7][2][0][4] = json!(800);
    let report = replay(&regressed, &before)?;
    let last = report.last().unwrap();
    assert_eq!(last[3]["decision"], "holdout");
    assert_eq!(last[3]["fallback"], "wtn.snapshot");
    assert!(last[3]["selected"].is_null());
    assert_eq!(last[3]["authority"], json!([]));
    Ok(())
}
