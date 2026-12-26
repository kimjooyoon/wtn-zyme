fn probe_profile() -> R<Value> {
    serde_json::from_str(include_str!("../../../perf/probe.json")).map_err(|_| (31, 0))
}

pub(super) fn probe(raw: &Value) -> R<Value> {
    let [kind, scenarios] = list(raw)? else {
        return Err((27, 0));
    };
    let p = probe_profile()?;
    let rows = list(scenarios)?;
    let witnesses = list(&p["witness"])?;
    if *kind != p["id"] || rows.len() != witnesses.len() {
        return Err((31, 0));
    }
    let mut out = Vec::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        let [index, ledger, lanes] = list(row)? else {
            return Err((27, i));
        };
        let [before, after] = list(lanes)? else {
            return Err((27, i));
        };
        let [a, s, t] = list(before)? else {
            return Err((27, i));
        };
        let [b, u, v] = list(after)? else {
            return Err((27, i));
        };
        if s != u || json!([index, ledger, s, [a, b]]) != witnesses[i] {
            return Err((31, i));
        }
        let measured = |x: &Value| -> R<[Series; 3]> {
            let [time, agent, wtn] = list(x)? else {
                return Err((27, i));
            };
            Ok([
                reuse_samples(time)?,
                reuse_samples(agent)?,
                reuse_samples(wtn)?,
            ])
        };
        let x = measured(t)?;
        let y = measured(v)?;
        let grades = [0, 1, 2].map(|j| grade(x[j], y[j]));
        let masks = [0, 1, 2].map(|j| regressions(x[j], y[j]));
        let wire = |r: &Value| -> R<u64> { Ok(n(&r[4])? + n(&r[5])?) };
        let ok = n(&b[0])? <= n(&a[0])?
            && wire(b)? < wire(a)?
            && grades.iter().all(|r| r[1] <= r[0])
            && grades.iter().any(|r| r[3] == 1)
            && masks == [0; 3];
        out.push(json!([index, if ok { 627 } else { 0 }, grades, masks]));
    }
    Ok(json!([632, out]))
}

#[cfg(test)]
#[test]
fn projection_replays_only_bound_paired_runs() {
    let p = probe_profile().unwrap();
    let rows: Vec<_> = list(&p["witness"])
        .unwrap()
        .iter()
        .map(|r| {
            let lane =
                |i: usize, c: u64| json!([r[3][i], r[2], [vec![c; 5], vec![100; 5], vec![100; 5]]]);
            json!([r[0], r[1], [lane(0, 100), lane(1, 50)]])
        })
        .collect();
    let raw = json!([632, rows]);
    let decision = probe(&raw).unwrap();
    for i in 0..3 {
        assert_eq!(decision[1][i][1], 627);
    }
    assert_eq!(decision[1][3][1], 0);
    for (key, bad) in [
        ("/0", json!(624)),
        ("/1/1/0", json!(0)),
        ("/1/0/1", json!("x")),
        ("/1/0/2/1/1", json!("x")),
        ("/1/3/2/0/0/1", json!(1)),
        ("/1/2/2/1/2/2/0", json!(0)),
        ("/1/0/2/1/2", json!([])),
    ] {
        let mut r = raw.clone();
        *r.pointer_mut(key).unwrap() = bad;
        assert!(probe(&r).is_err(), "{key}");
    }
    for m in 0..3 {
        let mut r = raw.clone();
        r[1][2][2][1][2][m][3] = json!(104);
        let decision = probe(&r).unwrap();
        assert_eq!(decision[1][2][1], 0);
        assert_eq!(decision[1][2][3][m], 8);
        assert_eq!(decision[1][1][1], 627);
    }
}
