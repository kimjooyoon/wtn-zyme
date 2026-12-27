use super::{R, Value, json, list, n, replay};

const N: usize = 31;
const MAX_SPREAD: u64 = 300;
type Costs = [[[u64; N]; 2]; 2];

fn bounds(values: &mut [u64; N]) -> [u64; 4] {
    values.sort_unstable();
    let lo = values[0];
    let hi = values[N - 1];
    let spread = (u128::from(hi - lo) * 10000).div_ceil(u128::from(lo));
    [lo, values[N / 2], hi, spread.try_into().unwrap_or(u64::MAX)]
}

pub(in crate::checks) fn grade(op: &str, mode: u64, mut costs: Costs) -> Value {
    let [a, b] = costs.each_mut().map(|s| s.each_mut().map(bounds));
    let metrics = [0, 1];
    let stable = metrics.map(|i| a[i][3].max(b[i][3]) <= MAX_SPREAD);
    let safe = metrics.map(|i| b[i][2] <= a[i][0]);
    let gains = metrics.map(|i| u128::from(b[i][2]) * 100 < u128::from(a[i][0]) * 97);
    let eligible = stable == [true; 2] && safe == [true; 2];
    let choice = if eligible && gains.contains(&true) {
        mode
    } else {
        0
    };
    json!({
        "op":op, "mode":mode, "choice":choice, "before":a, "after":b,
        "stable":stable, "no_loss":safe, "gains":gains,
        "median_1000x":metrics.map(|i| a[i][1] / b[i][1] >= 1000),
        "met_1000x":metrics.map(|i| eligible && a[i][0] / b[i][2] >= 1000)
    })
}

fn parse(v: &Value) -> R<[Costs; 2]> {
    let rows = list(v)?;
    if rows.len() != N {
        return Err((31, 8));
    }
    let mut out = [[[[0; N]; 2]; 2]; 2];
    for (i, row) in rows.iter().enumerate() {
        if list(row)?.len() != 3 || row[0] != i || row[1] != i % 2 || list(&row[2])?.len() != 2 {
            return Err((31, 8));
        }
        for (op, group) in out.iter_mut().zip(list(&row[2])?) {
            if list(group)?.len() != 2 {
                return Err((31, 8));
            }
            for (side, costs) in op.iter_mut().zip(list(group)?) {
                if list(costs)?.len() != 2 {
                    return Err((31, 8));
                }
                for (metric, cost) in side.iter_mut().zip(list(costs)?) {
                    metric[i] = n(cost)?;
                    if metric[i] == 0 {
                        return Err((31, 8));
                    }
                }
            }
        }
    }
    Ok(out)
}

pub(in crate::checks) fn decide(guards: &Value, raw: &Value) -> R<Value> {
    let selection = replay(guards, raw, true)?;
    let v = &raw["paired"];
    if v.as_object().map(|m| m.len()) != Some(4)
        || v["v"] != 1
        || v["modes"] != selection[3]
        || v["witness"] != raw["matched"][1]
    {
        return Err((31, 8));
    }
    let [add, snapshot] = parse(&v["pairs"])?;
    Ok(json!({
        "v":1, "pairs":N, "dispatch":false, "retry":false,
        "scope":"matched.witness.1", "metrics":["elapsed_ns","peak_rss_B"],
        "fields":["min","p50","max","spread_bp"], "limit_bp":MAX_SPREAD,
        "rows":[grade("wtn.add",n(&selection[3][0])?,add),
                grade("wtn.snapshot",n(&selection[3][1])?,snapshot)]
    }))
}

pub(in crate::checks) fn fold(v: &Value) -> R<Value> {
    triple("fold", v)
}

pub(in crate::checks) fn triple(key: &str, v: &Value) -> R<Value> {
    let spec = &crate::checks::schema()[key];
    let mode = n(&spec["arms"][2])?;
    let prior_name = format!("bridge.{}", n(&spec["arms"][1])?);
    let profiles = list(v)?;
    if profiles.len() != 2 {
        return Err((31, 8));
    }
    let mut trials = Vec::new();
    let mut winner = mode;
    for (case, profile) in profiles.iter().enumerate() {
        if list(profile)?.len() != 2
            || profile[0] != spec["profiles"][case]
            || list(&profile[1])?.len() != N
        {
            return Err((31, 8));
        }
        let mut samples = [[[0; N]; 2]; 3];
        for (i, row) in list(&profile[1])?.iter().enumerate() {
            if list(row)?.len() != 3 || row[0] != i || row[1] != i % 3 || list(&row[2])?.len() != 3
            {
                return Err((31, 8));
            }
            for (arm, pair) in samples.iter_mut().zip(list(&row[2])?) {
                if list(pair)?.len() != 2 {
                    return Err((31, 8));
                }
                for (col, x) in arm.iter_mut().zip(list(pair)?) {
                    let cost = n(x)?;
                    if !(1..1 << 39).contains(&cost) {
                        return Err((31, 8));
                    }
                    col[i] = cost;
                }
            }
        }
        let [wtn, prior, folded] = samples;
        let rows = [
            grade("wtn.snapshot", mode, [wtn, folded]),
            grade(&prior_name, mode, [prior, folded]),
        ];
        if rows.iter().any(|r| {
            r["stable"] != json!([true, true])
                || r["no_loss"] != json!([true, true])
                || (case == 0 && r["choice"] != mode)
        }) {
            winner = 0;
        }
        trials.push(json!({"subject":profile[0],"rows":rows}));
    }
    Ok(
        json!({"v":1,"choice":winner,"dispatch":false,"retry":false,"pairs":N,"limit_bp":MAX_SPREAD,
        "arms":spec["arms"],"order":"rotate3","profiles":trials}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fold_requires_both_references_and_keeps_the_tail_neutral() {
        let spec = &crate::checks::schema()["fold"]["profiles"];
        let mut raw = json!([0, 1].map(|k| {
            json!([
                spec[k],
                (0..N)
                    .map(|i| json!([
                        i,
                        i % 3,
                        [
                            [200, 100],
                            [120, 100],
                            [if k == 0 { 100 } else { 120 }, 100]
                        ]
                    ]))
                    .collect::<Vec<_>>()
            ])
        }));
        assert_eq!(fold(&raw).unwrap()["choice"], 75);
        let mut cycle = raw.clone();
        assert!(triple("cycle", &cycle).is_err());
        for k in 0..2 {
            cycle[k][0] = crate::checks::schema()["cycle"]["profiles"][k].clone();
        }
        let result = triple("cycle", &cycle).unwrap();
        assert_eq!(result["choice"], 77);
        assert_eq!(result["dispatch"], false);
        cycle[1][1][30][2][2][0] = json!(121);
        assert_eq!(triple("cycle", &cycle).unwrap()["choice"], 0);
        raw[1][1][30][2][2][0] = json!(121);
        assert_eq!(fold(&raw).unwrap()["choice"], 0);
        raw[1][1][30][2][2][0] = json!(120);
        for row in raw[0][1].as_array_mut().unwrap() {
            row[2][1][0] = json!(100);
        }
        assert_eq!(fold(&raw).unwrap()["choice"], 0);
        raw[0][1][1][1] = json!(0);
        assert!(fold(&raw).is_err());
    }

    #[test]
    fn spread_and_regression_hold_even_on_a_large_median_gain() {
        let mut costs = [[[100_000; N]; 2], [[100; N], [100_000; N]]];
        let row = |x| grade("wtn.add", 72, x);
        assert_eq!(row(costs)["choice"], 72);
        assert_eq!(row(costs)["met_1000x"], json!([true, false]));
        costs[1][0][1] = 103;
        assert_eq!(row(costs)["choice"], 72);
        assert_eq!(row(costs)["met_1000x"][0], false);
        costs[1][0][1] = 104;
        assert_eq!(row(costs)["choice"], 0);
        costs[1][0][1] = 100;
        costs[1][1][30] += 1;
        assert_eq!(row(costs)["choice"], 0);
        assert_eq!(row(costs)["median_1000x"][0], true);
        assert_eq!(row(costs)["met_1000x"][0], false);
    }

    #[test]
    fn no_gain_at_three_percent_and_no_overflow() {
        let mut costs = [[[100; N]; 2], [[97; N]; 2]];
        assert_eq!(grade("wtn.snapshot", 71, costs)["choice"], 0);
        costs[0][1] = [u64::MAX; N];
        assert_eq!(grade("wtn.snapshot", 71, costs)["choice"], 71);
        costs[0][0][0] = u64::MAX;
        assert_eq!(grade("wtn.snapshot", 71, costs)["choice"], 0);
    }

    #[test]
    fn pair_order_and_positive_costs_are_mandatory() {
        let mut xs = json!(
            (0..N)
                .map(|i| json!([i, i % 2, ([[[2; 2]; 2]; 2])]))
                .collect::<Vec<_>>()
        );
        assert_eq!(parse(&xs).unwrap()[1][1][0][0], 2);
        xs[1][1] = json!(0);
        assert!(parse(&xs).is_err());
        xs[1][1] = json!(1);
        xs[30][2][0][1][1] = json!(0);
        assert!(parse(&xs).is_err());
    }
}
