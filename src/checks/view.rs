use super::{R, Value, json, list, n};
use crate::library::Bank;

type Series = [u64; 5];

fn series(raw: &Value, key: &str, metric: usize) -> R<Series> {
    let (samples, summary) = [("samples_ns", "cold_ns"), ("samples_rss", "peak_rss_bytes")][metric];
    let mut out = [0; 5];
    let xs = list(&raw[samples][key])?;
    if xs.len() != 5 {
        return Err((31, 1));
    }
    for (x, v) in out.iter_mut().zip(xs) {
        *x = n(v)?;
        if *x == 0 {
            return Err((31, 1));
        }
    }
    if raw[summary][key] != median(out) {
        return Err((31, 2));
    }
    Ok(out)
}
fn median(mut v: Series) -> u64 {
    v.sort_unstable();
    v[2]
}

fn grade(base: Series, candidate: Series) -> [u64; 5] {
    let a = median(base);
    let b = median(candidate);
    let better = |x: u64, y: u64| u128::from(y) * 100 < u128::from(x) * 97;
    let wins = base
        .into_iter()
        .zip(candidate)
        .filter(|&(x, y)| better(x, y))
        .count() as u64;
    [
        a,
        b,
        wins,
        u64::from(wins >= 4 && better(a, b)),
        u64::from(a / b >= 1000),
    ]
}

fn pair(write: [Series; 2], read: [Series; 2]) -> R<[Series; 2]> {
    let mut base = [[0; 5]; 2];
    for j in 0..5 {
        base[0][j] = write[0][j].checked_add(read[0][j]).ok_or((31, 3))?;
        base[1][j] = write[1][j].max(read[1][j]);
    }
    Ok(base)
}

fn route(p: &crate::Plan, r: &Value, base: u64, claim: &Value) -> R<(u64, [Series; 2])> {
    let series_for = |m| -> R<[Series; 2]> {
        let key = format!("bridge.{m}");
        Ok([series(r, &key, 0)?, series(r, &key, 1)?])
    };
    let candidates = [series_for(base)?, series_for(base + 2)?];
    let [[a, b], [x, y]] = candidates.map(|v| v.map(median));
    let trace = p.trace(&[a, b, x, y, base], &[]);
    let right = usize::from(u128::from(a) * u128::from(b) >= u128::from(x) * u128::from(y));
    let mode = base + right as u64 * 2;
    if trace[3] != json!([1, [[0, mode]]]) || *claim != json!([mode, [a, b, x, y], trace]) {
        return Err((31, 4));
    }
    Ok((mode, candidates[right]))
}

fn improvement(rows: [[u64; 5]; 2]) -> u64 {
    if rows.iter().any(|v| v[1] > v[0]) {
        0
    } else {
        rows[0][3] + 2 * rows[1][3]
    }
}

type Peak = (u64, [u64; 2], [u64; 2], [u64; 2], u8, u8);

fn regressions(base: Series, candidate: Series) -> u8 {
    base.into_iter()
        .zip(candidate)
        .enumerate()
        .fold(0u8, |acc, (i, (before, after))| {
            acc | (u8::from(u128::from(after) * 100 > u128::from(before) * 103) << i)
        })
}

fn peaks(metric: u64, wtn: Series, split: Series, candidate: Series) -> Peak {
    let high = |v: Series| {
        let mut i = 0;
        for (j, x) in v.iter().enumerate().skip(1) {
            if *x > v[i] {
                i = j;
            }
        }
        [i as u64, v[i]]
    };
    (
        metric,
        high(wtn),
        high(split),
        high(candidate),
        regressions(wtn, candidate),
        regressions(split, candidate),
    )
}

fn bounded(
    mode: u64,
    approved: u64,
    split: [u64; 2],
    wtn: [Series; 2],
    prior: [Series; 2],
    candidate: [Series; 2],
) -> Value {
    let rows = [0, 1].map(|i| peaks([1, 4][i], wtn[i], prior[i], candidate[i]));
    let clean = rows.iter().all(|r| r.4 == 0 && r.5 == 0);
    json!([
        567,
        if approved != 0 && clean { mode } else { 0 },
        mode,
        split,
        rows
    ])
}

pub(super) fn replay(guards: &Value, r: &Value, strict: bool) -> R<Value> {
    let spec: Value =
        serde_json::from_str(include_str!("../../perf/protocol.json")).map_err(|_| (31, 0))?;
    let witness = &spec["matched"]["witness"];
    let proof = &r["commit_view"];
    if guards["commit_view"] != spec["commit_view"]["checks"]
        || proof["plans"] != spec["commit_view"]["plans"]
        || guards["matched"] != spec["matched"]["expected"]
        || r["matched"] != *witness
        || proof["train"] != json!([witness[0], witness[0]])
        || r["n"] != 4096
        || r["bytes"] != witness[0][0][0]
        || r["repeats"] != 5
    {
        return Err((31, 0));
    }
    compare(r, proof, witness, strict, false)
}

pub(super) fn append(guards: &Value, raw: &Value) -> R<Value> {
    let spec: Value =
        serde_json::from_str(include_str!("../../perf/protocol.json")).map_err(|_| (31, 0))?;
    let r = &raw["append"];
    let witness = &spec["append"]["witness"];
    if guards["commit_view"] != spec["commit_view"]["checks"]
        || guards["matched"] != spec["matched"]["expected"]
        || r["witness"] != *witness
        || list(witness)?.len() != 2
        || r["repeats"] != 5
        || list(&r["route"])?.len() != 3
    {
        return Err((31, 0));
    }
    compare(r, r, witness, false, true)
}

fn compare(r: &Value, proof: &Value, witness: &Value, strict: bool, append: bool) -> R<Value> {
    let combined = &proof["baseline"];
    let routes = if append {
        [&r["route"][0], &r["route"][1], &r["route"][2]]
    } else {
        [&r["route"][2], &r["route"][3], &proof["route"]]
    };
    let baseline = pair(
        [series(r, "wtn.add", 0)?, series(r, "wtn.add", 1)?],
        [series(r, "wtn.snapshot", 0)?, series(r, "wtn.snapshot", 1)?],
    )?;
    if *combined != json!([baseline[0], baseline[1], baseline.map(median)]) {
        return Err((31, 3));
    }
    let job: Value = serde_json::from_str(include_str!("../../ci/5.json")).map_err(|_| (31, 4))?;
    let p = Bank::default().product(&job)?;
    let (mode, candidate) = route(&p.plan, r, 74, routes[2])?;
    let (save, write) = route(&p.plan, r, 70, routes[0])?;
    let (load, read) = route(&p.plan, r, 71, routes[1])?;
    let prior = pair(write, read)?;
    let stats = [0, 1].map(|i| grade(baseline[i], candidate[i]));
    let delta = [0, 1].map(|i| grade(prior[i], candidate[i]));
    let met = stats[0][4] + 2 * stats[1][4];
    let approved = improvement(stats) & improvement(delta);
    let holdout = if append {
        json!([mode, 19])
    } else {
        json!([mode, witness[1]])
    };
    if proof["holdout"] != holdout {
        return Err((31, 5));
    }
    let peaks = bounded(mode, approved, [save, load], baseline, prior, candidate);
    if strict {
        return Ok(peaks);
    }
    let work = if append { 33 } else { 31 } + (mode - 74) / 2;
    Ok(json!([
        [
            if append { 572 } else { 533 },
            if append {
                n(&peaks[1])?
            } else if approved != 0 {
                mode
            } else {
                0
            },
            mode,
            approved,
            met
        ],
        [work, 1, stats[0]],
        [work, 4, stats[1]],
        [[save, load], 1, delta[0]],
        [[save, load], 4, delta[1]],
        if append {
            json!([witness[0][0], witness[1][0]])
        } else {
            json!([
                witness[0][0][1],
                witness[0][2][1],
                witness[1][0][1],
                witness[1][2][1]
            ])
        },
        if append {
            peaks
        } else {
            proof["plans"].clone()
        }
    ]))
}

fn decide(
    work: u64,
    mode: u64,
    split: [u64; 2],
    bases: [[Series; 2]; 3],
    candidate: [Series; 2],
) -> Value {
    let grades = bases.map(|base| [0, 1].map(|i| grade(base[i], candidate[i])));
    let masks = bases.map(|base| [0, 1].map(|i| regressions(base[i], candidate[i])));
    let [wtn, prior, full] = grades.map(improvement);
    let permit = mode == 76 && wtn & prior != 0 && full != 0 && masks == [[0; 2]; 3];
    json!([work, if permit { 76 } else { 0 }, split, grades, masks])
}

pub(super) fn isolated(guards: &Value, raw: &Value) -> R<Value> {
    let fresh = replay(guards, raw, false)?;
    let prior = append(guards, raw)?;
    let spec: Value =
        serde_json::from_str(include_str!("../../perf/protocol.json")).map_err(|_| (31, 0))?;
    if guards["view_bin"] != spec["view_bin"]["checks"]
        || raw["view_bin"] != raw["matched"]
        || raw["append"]["view_bin"] != raw["append"]["witness"]
    {
        return Err((31, 6));
    }
    let check = |r: &Value, decision: &Value, work: u64| -> R<Value> {
        let both = |k: &str| -> R<[Series; 2]> { Ok([series(r, k, 0)?, series(r, k, 1)?]) };
        let split = [n(&decision[3][0][0])?, n(&decision[3][0][1])?];
        let [save, load] = split.map(|m| format!("bridge.{m}"));
        let bases = [
            pair(both("wtn.add")?, both("wtn.snapshot")?)?,
            pair(both(&save)?, both(&load)?)?,
            both("bridge.76")?,
        ];
        Ok(decide(
            work,
            n(&decision[0][2])?,
            split,
            bases,
            both("view.76")?,
        ))
    };
    Ok(json!([
        575,
        check(raw, &fresh, 35)?,
        check(&raw["append"], &prior, 36)?
    ]))
}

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
        serde_json::from_str(include_str!("../../perf/protocol.json")).map_err(|_| (31, 0))?;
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
        serde_json::from_str(include_str!("../../perf/protocol.json")).map_err(|_| (31, 0))?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smaller_ir_never_offsets_a_cpu_or_rss_regression() {
        let controls = [[[200; 5]; 2], [[100; 5]; 2]];
        let pick = |bytes, rss| program_choice(39, bytes, &controls, [[50; 5], rss]);
        let hit = pick([1000, 1], [100; 5]);
        assert_eq!(hit[1], 78);
        assert_eq!(hit[2], json!([1000, 1, true]));
        assert_eq!(hit[3][0][0][4], 0);
        assert_eq!(pick([1, 1], [60; 5])[1], 0);
        assert_eq!(pick([1000, 1], [101; 5])[1], 0);
        let spike = pick([1000, 1], [80, 80, 104, 80, 80]);
        assert_eq!(spike[1], 0);
        assert_eq!(spike[4], json!([[0, 0], [0, 4]]));
        assert_eq!(
            program_choice(39, [1000, 1], &controls, [[105; 5], [60; 5]])[1],
            0
        );
    }

    #[test]
    fn initial_fit_must_be_recovered_in_every_pair() {
        assert_eq!(crossover([100; 5], [94; 5], [50; 5]), Some(3));
        assert_eq!(crossover([100; 5], [94; 5], [50, 50, 50, 96, 50]), Some(95));
        assert_eq!(crossover([100; 5], [1; 5], [97; 5]), None);
        assert_eq!(crossover([100; 5], [1; 5], [120; 5]), None);
        assert_eq!(crossover([u64::MAX; 5], [u64::MAX; 5], [1; 5]), Some(2));
    }

    #[test]
    fn isolated_view_requires_both_controls_and_all_paired_bounds() {
        let bases = [[[300; 5]; 2], [[150; 5]; 2], [[100; 5]; 2]];
        let pick = |m, time, rss| decide(35, m, [72, 73], bases, [time, rss]);
        let ok = pick(76, [100; 5], [80; 5]);
        assert_eq!(ok[1], 76);
        assert_eq!(ok[4], json!([[0, 0], [0, 0], [0, 0]]));
        assert_eq!(pick(76, [101; 5], [80; 5])[1], 0);
        assert_eq!(pick(76, [100; 5], [100; 5])[1], 0);
        assert_eq!(pick(74, [20; 5], [20; 5])[1], 0);
        let spike = pick(76, [80, 80, 104, 80, 80], [80; 5]);
        assert_eq!(spike[1], 0);
        assert_eq!(spike[4], json!([[0, 0], [0, 0], [4, 0]]));
        for i in 0..3 {
            let mut changed = bases;
            changed[i][1][0] = 60;
            assert_eq!(decide(36, 76, [72, 73], changed, [[80; 5]; 2])[1], 0);
        }
    }

    #[test]
    fn no_automatic_switch_on_a_split_path_regression() {
        let steady = grade([100; 5], [100; 5]);
        let faster = grade([100; 5], [60; 5]);
        let larger = grade([100; 5], [101; 5]);
        assert_eq!(improvement([faster, larger]), 0);
        assert_eq!(improvement([steady, faster]), 2);
        assert_eq!(improvement([faster, steady]), 1);
        assert_eq!(improvement([faster, faster]), 3);
        assert!(pair([[u64::MAX; 5]; 2], [[1; 5]; 2]).is_err());
    }

    #[test]
    fn a_single_outlier_masks_only_its_pair_and_blocks_the_strict_route() {
        let baseline = [[200; 5]; 2];
        let split = [[100; 5]; 2];
        let guard =
            |approval, mem| bounded(76, approval, [72, 73], baseline, split, [[40; 5], mem]);
        let clean = guard(1, [100, 100, 100, 103, 103]);
        assert_eq!(clean[1], 76);
        assert_eq!(clean[4][1], json!([4, [0, 200], [0, 100], [3, 103], 0, 0]));
        assert_eq!(guard(0, [50; 5])[1], 0);
        let spike = guard(1, [100, 100, 100, 104, 100]);
        assert_eq!(spike[1], 0);
        assert_eq!(spike[4][1], json!([4, [0, 200], [0, 100], [3, 104], 0, 8]));
        let ceiling = peaks(1, [u64::MAX; 5], [1; 5], [u64::MAX; 5]);
        assert_eq!(ceiling.4, 0);
        assert_eq!(ceiling.5, 31);
    }

    #[test]
    fn four_pairs_and_a_median_beyond_the_margin_are_needed() {
        assert_eq!(grade([100; 5], [97; 5]), [100, 97, 0, 0, 0]);
        assert_eq!(grade([100; 5], [96, 96, 96, 97, 97]), [100, 96, 3, 0, 0]);
        assert_eq!(grade([100; 5], [96, 96, 96, 96, 101]), [100, 96, 4, 1, 0]);
        assert_eq!(grade([u64::MAX; 5], [1; 5])[3..], [1, 1]);
    }
}
