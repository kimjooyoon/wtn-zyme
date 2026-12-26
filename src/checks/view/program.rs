fn program_choice(
    work: usize,
    bytes: [u64; 2],
    controls: &[[Series; 2]],
    candidate: [Series; 2],
) -> Value {
    let grades: Vec<_> = controls
        .iter()
        .map(|base| [0, 1].map(|i| grade(base[i], candidate[i])))
        .collect();
    let masks: Vec<_> = controls
        .iter()
        .map(|base| [0, 1].map(|i| regressions(base[i], candidate[i])))
        .collect();
    let [full, frame] = bytes;
    let permit = frame > 0
        && frame < full
        && controls.len() >= 2
        && grades.iter().all(|&row| improvement(row) != 0)
        && masks.iter().all(|v| *v == [0, 0]);
    json!([
        work,
        if permit { 78 } else { 0 },
        [full, frame, frame > 0 && full / frame >= 1000],
        grades,
        masks
    ])
}

pub(super) fn program(guards: &Value, raw: &Value, paired: bool) -> R<Value> {
    let prior = isolated(guards, raw)?;
    let spec: Value =
        serde_json::from_str(include_str!("../../../perf/protocol.json")).map_err(|_| (31, 0))?;
    let proof = &spec["program"];
    if guards["program"] != proof["checks"] || raw["program_full"]["program"] != proof["witness"][2]
    {
        return Err((31, 8));
    }
    if paired {
        let [rev, old, new] = list(&raw["program_prior"])? else {
            return Err((31, 8));
        };
        let contract = &proof["compare"];
        if !guards["scope"].is_array()
            || guards["scope"] != contract["scope"]
            || rev != &contract["source"]
            || !super::pin(rev, 40)
            || !super::pin(old, 64)
            || !super::pin(new, 64)
            || old == new
        {
            return Err((31, 8));
        }
    } else if guards.get("scope").is_some() || raw.get("program_prior").is_some() {
        return Err((31, 8));
    }
    let mut out = vec![json!(594)];
    for (i, r) in [raw, &raw["append"], &raw["program_full"]]
        .into_iter()
        .enumerate()
    {
        let both = |key: &str| -> R<[Series; 2]> { Ok([series(r, key, 0)?, series(r, key, 1)?]) };
        let baseline = pair(both("wtn.add")?, both("wtn.snapshot")?)?;
        let mut controls = vec![baseline, both("view.76")?];
        if i < 2 {
            let cases = list(&r["program"])?;
            if cases.len() != 2
                || cases
                    .iter()
                    .enumerate()
                    .any(|(j, case)| case != &json!([proof["witness"][i][j], r["view_bin"][j]]))
            {
                return Err((31, 8));
            }
            let split = &prior[i + 1][2];
            let key = |k: usize| format!("bridge.{}", split[k]);
            controls.push(pair(both(&key(0))?, both(&key(1))?)?);
            controls.push(both("bridge.76")?);
        } else if r["repeats"] != 5
            || r["baseline"] != json!([baseline[0], baseline[1], baseline.map(median)])
        {
            return Err((31, 8));
        }
        if paired {
            controls.push(both("prior.78")?);
        } else if ["samples_ns", "samples_rss", "cold_ns", "peak_rss_bytes"]
            .iter()
            .any(|key| r[key].get("prior.78").is_some())
        {
            return Err((31, 8));
        }
        let stamp = &proof["witness"][i][0];
        out.push(program_choice(
            37 + i,
            [n(&stamp[0])?, n(&stamp[1])?],
            &controls,
            both("program.78")?,
        ));
    }
    Ok(Value::Array(out))
}

fn crossover(flat: Series, fit: Series, reuse: Series) -> Option<u64> {
    let mut times = 1;
    for i in 0..5 {
        let saved = (u128::from(flat[i]) * 97).checked_sub(u128::from(reuse[i]) * 100)?;
        let k = (u128::from(fit[i]) * 100).checked_div(saved)? + 1;
        times = times.max(u64::try_from(k).ok()?);
    }
    Some(times)
}

pub(super) fn writes(guards: &Value, raw: &Value) -> R<Value> {
    replay(guards, raw, false)?;
    let spec: Value =
        serde_json::from_str(include_str!("../../../perf/protocol.json")).map_err(|_| (31, 0))?;
    let r = &raw["series"];
    let plans = &raw["commit_view"]["writes"];
    let stamp = &r["witness"];
    if r["repeats"] != 5 || *stamp != spec["series"]["witness"] || *plans != spec["series"]["plans"]
    {
        return Err((31, 7));
    }
    let samples = |k| -> R<[Series; 2]> { Ok([series(r, k, 0)?, series(r, k, 1)?]) };
    let flat = samples("literal")?;
    let fit = samples("fit")?;
    let reuse = samples("reuse")?;
    let grades = [0, 1].map(|i| grade(flat[i], reuse[i]));
    let mask = [0, 1].map(|i| regressions(flat[i], reuse[i]));
    let permit = improvement(grades) != 0 && mask == [0; 2];
    let fit_mask = regressions(flat[1], fit[1]);
    let k = crossover(flat[0], fit[0], reuse[0]);
    let with_fit = k.filter(|_| permit && fit_mask == 0 && median(fit[1]) <= median(flat[1]));
    Ok(json!([
        579,
        [plans[0], plans[1], stamp[0]],
        [
            stamp[3],
            stamp[4],
            n(&stamp[3][0])? / n(&stamp[3][2])?.max(1) >= 1000
        ],
        grades[0],
        grades[1],
        mask,
        permit,
        [median(fit[0]), median(fit[1]), fit_mask],
        [k, with_fit]
    ]))
}
