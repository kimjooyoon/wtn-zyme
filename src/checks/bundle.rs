use super::{R, Value, json, list, n};
use crate::checks::view::paired::grade;
use std::sync::OnceLock;

pub fn contract() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| serde_json::from_str(include_str!("../../ci/bundle.json")).unwrap())
}

pub fn score(samples: &Value) -> R<Value> {
    let spec = contract();
    let subjects = list(&spec["subjects"])?;
    let profiles = list(samples)?;
    if subjects.len() != 3 || profiles.len() != subjects.len() {
        return Err((31, 13));
    }
    let mut results = Vec::new();
    let mut allowed = true;
    for (k, (profile, expected)) in profiles.iter().zip(subjects).enumerate() {
        let [subject, raw] = list(profile)? else {
            return Err((27, k));
        };
        if subject != expected || list(raw)?.len() != 31 {
            return Err((31, k));
        }
        let mut costs = [[[0; 31]; 2]; 2];
        for (i, row) in list(raw)?.iter().enumerate() {
            let [index, arm, pair] = list(row)? else {
                return Err((27, i));
            };
            if *index != i || *arm != i % 2 || list(pair)?.len() != 2 {
                return Err((31, i));
            }
            for (side, values) in costs.iter_mut().zip(list(pair)?) {
                if list(values)?.len() != 2 {
                    return Err((27, i));
                }
                for (series, value) in side.iter_mut().zip(list(values)?) {
                    let x = n(value)?;
                    if !(1..1 << 39).contains(&x) {
                        return Err((31, i));
                    }
                    series[i] = x;
                }
            }
        }
        let verdict = grade("task.run", 71, costs);
        allowed &= verdict["stable"] == json!([true, true])
            && verdict["no_loss"] == json!([true, true])
            && (k == 2 || verdict["choice"] == 71);
        results.push(verdict);
    }
    Ok(
        json!({"v":1,"scope":"ordered_preview_data","arms":[52,71],"pairs":31,"order":"alternate",
            "metrics":["elapsed_ns","peak_rss_B"],"fields":["min","p50","max","spread_bp"],
            "limit_bp":300,"choice":if allowed {71}else{0},"rows":results,
            "dispatch":false,"retry":false,"promote":false,"authority":[]}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_order_and_costs_or_hold() {
        let mut data = Value::Array(
            list(&contract()["subjects"])
                .unwrap()
                .iter()
                .map(|s| {
                    json!([
                        s,
                        (0..31)
                            .map(|i| json!([i, i % 2, [[1000, 100], [900, 100]]]))
                            .collect::<Vec<_>>()
                    ])
                })
                .collect(),
        );
        assert_eq!(score(&data).unwrap()["choice"], 71);
        data[2][1][30][2][1][1] = json!(101);
        assert_eq!(score(&data).unwrap()["choice"], 0);
        data[2][1][30][2][1][1] = json!(100);
        data[0][1][7][2][1][0] = json!(850);
        assert_eq!(score(&data).unwrap()["choice"], 0);
        data[0][1][7][2][1][0] = json!(0);
        assert!(score(&data).is_err());
    }
}
