fn reuse_profile() -> R<Value> {
    serde_json::from_str(include_str!("../../../perf/reuse.json")).map_err(|_| (31, 0))
}

fn reuse_samples(x: &Value) -> R<Series> {
    let v: Series = serde_json::from_value(x.clone()).map_err(|_| (27, 0))?;
    if v.contains(&0) {
        return Err((31, 0));
    }
    Ok(v)
}

pub(super) fn reuse(raw: &Value) -> R<Value> {
    let [kind, scope, samples] = list(raw)? else {
        return Err((27, 0));
    };
    let profile = reuse_profile()?;
    if kind != &profile["id"] || scope != &profile["scope"] {
        return Err((31, 0));
    }
    let [full, index, summary] = list(samples)? else {
        return Err((27, 1));
    };
    let mut cost = [[[0; 5]; 2]; 3];
    let mut wire = [0; 3];
    for (i, record) in [full, index, summary].into_iter().enumerate() {
        let [sent, received, ns, rss, digest] = list(record)? else {
            return Err((27, i));
        };
        let sent = n(sent)?;
        let received = n(received)?;
        if !(1..=1 << 24).contains(&sent)
            || !(1..=1 << 24).contains(&received)
            || !super::pin(digest, 64)
        {
            return Err((31, i));
        }
        if profile["witness"][i] != json!([sent, received, digest]) {
            return Err((31, i));
        }
        wire[i] = sent + received;
        cost[i] = [reuse_samples(ns)?, reuse_samples(rss)?];
    }
    if full[4] != index[4] || summary[4] == index[4] {
        return Err((31, 1));
    }
    let [base, candidate, _] = cost;
    let grades = [0, 1].map(|i| grade(base[i], candidate[i]));
    let masks = [0, 1].map(|i| regressions(base[i], candidate[i]));
    let select = wire[1] < wire[0] && improvement(grades) != 0 && masks == [0, 0];
    Ok(json!([
        624,
        if select { 616 } else { 0 },
        wire,
        grades,
        masks
    ]))
}

#[cfg(test)]
#[test]
fn reuse_requires_same_plans_and_stable_costs() {
    let p = reuse_profile().unwrap();
    let row = |i: usize, ns: u64, rss: u64| {
        let r = &p["witness"][i];
        json!([r[0], r[1], vec![ns; 5], vec![rss; 5], r[2]])
    };
    let data = json!([
        624,
        [133, 3, 24],
        [row(0, 100, 100), row(1, 50, 95), row(2, 1, 1)]
    ]);
    assert_eq!(reuse(&data).unwrap()[1], 616);
    for (path, x) in [
        ("/2/1/3/1", json!(104)),
        ("/2/1/2/0", json!(104)),
        ("/2/1/2", json!(vec![101; 5])),
    ] {
        let mut altered = data.clone();
        *altered.pointer_mut(path).unwrap() = x;
        assert_eq!(reuse(&altered).unwrap()[1], 0);
    }
    for (path, x) in [
        ("/2/1/0", json!(200)),
        ("/2/0/4", json!("f".repeat(64))),
        ("/2/1/3/0", json!(0)),
        ("/2/2/2", json!(vec![1; 4])),
        ("/1/0", json!(132)),
    ] {
        let mut altered = data.clone();
        *altered.pointer_mut(path).unwrap() = x;
        assert!(reuse(&altered).is_err());
    }
}
