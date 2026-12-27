use super::{R, Value, json, list, view::paired::grade};
use std::sync::OnceLock;

pub fn contract() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| serde_json::from_str(include_str!("../../ci/stream.json")).unwrap())
}

type Pair = (usize, usize, [[u64; 2]; 2]);

pub fn score(samples: &Value) -> R<Value> {
    let expected = list(&contract()["subjects"])?;
    let profiles = list(samples)?;
    if expected.len() != 3 || profiles.len() != expected.len() {
        return Err((31, 15));
    }
    let mut rows = Vec::new();
    let mut choices = Vec::new();
    for (k, (entry, subject)) in profiles.iter().zip(expected).enumerate() {
        let [bound, raw] = list(entry)? else {
            return Err((27, k));
        };
        if bound != subject || list(raw)?.len() != 31 {
            return Err((31, k));
        }
        let mut costs = [[[0; 31]; 2]; 2];
        for (i, row) in list(raw)?.iter().enumerate() {
            let (pos, first, arms): Pair =
                serde_json::from_value(row.clone()).map_err(|_| (27, i))?;
            if pos != i || first != i % 2 {
                return Err((31, i));
            }
            for (side, measured) in costs.iter_mut().zip(arms) {
                for (series, x) in side.iter_mut().zip(measured) {
                    if !(1..1 << 39).contains(&x) {
                        return Err((31, i));
                    }
                    series[i] = x;
                }
            }
        }
        let row = grade("task.batch", 1, costs);
        choices.push(row["choice"].clone());
        rows.push(row);
    }
    Ok(
        json!({"v":1,"scope":"same_batch_bytes","argv":[[22],[0]],"pairs":31,
        "order":"alternate","fields":["min","p50","max","spread_bp"],
        "metrics":["elapsed_ns","peak_rss_B"],"limit_bp":300,"choice":choices,
        "rows":rows,"dispatch":false,"retry":false,"promote":false,"authority":[]}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection_is_per_program_with_exact_bytes_and_two_resource_limits() {
        let pairs = (0..31)
            .map(|i| json!([i, i % 2, [[1000, 200], [900, 150]]]))
            .collect::<Vec<_>>();
        let mut v = Value::Array(
            list(&contract()["subjects"])
                .unwrap()
                .iter()
                .map(|s| json!([s, pairs]))
                .collect(),
        );
        assert_eq!(score(&v).unwrap()["choice"], json!([1, 1, 1]));
        v[0][1][0][2][1][0] = json!(926);
        v[1][1][0][2][1][1] = json!(151);
        assert_eq!(score(&v).unwrap()["choice"], json!([1, 1, 1]));
        v[0][1][0][2][1][0] = json!(928);
        v[1][1][0][2][1][1] = json!(201);
        assert_eq!(score(&v).unwrap()["choice"], json!([0, 0, 1]));
        v[1][0][3][1][1] = json!("stale");
        assert!(score(&v).is_err());
    }
}
