use super::{catalog, intent::intents};
use crate::{Result, Value, hash, json};

pub fn schema() -> Value {
    json!({
        "source":["graph_sha256","run","attempt","contract"],
        "body":["id","test","reference_ids","before_task","after_task","metric","unit","pairs"],
        "task":["fixture_sha256","oracle_sha256","scope_sha256","cpu_class","cache"],
        "platform":["arm64_apple","arm64_linux"],
        "cache":["cold","warm"],
        "pair":["index","reference_first_if_zero","observed","before","after"],
        "reducer":["component_min_before","component_max_after","worst_threshold","max_range_over_low_bp"],
        "sequence":["source","rows","batches"],
        "compile":[10,"62.json","plan.json","run","attempt","samples"],
        "automatic":"target/plan-samples.json"
    })
}

fn integer(x: &Value) -> Result<u64> {
    x.as_u64().ok_or_else(|| "unsigned".into())
}

fn array<const N: usize>(v: &Value) -> Result<&[Value; N]> {
    v.as_array()
        .ok_or("array")?
        .as_slice()
        .try_into()
        .map_err(|_| "shape".into())
}

fn task(v: &Value) -> Result<()> {
    let parts = array::<5>(v)?;
    if !parts[..3].iter().all(|x| {
        x.as_str()
            .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
    }) || !matches!(parts[3].as_str(), Some("arm64_linux" | "arm64_apple"))
        || !matches!(parts[4].as_str(), Some("cold" | "warm"))
    {
        return Err("scope".into());
    }
    Ok(())
}

fn batch(v: &Value) -> Result<Value> {
    let [id, test, reference, work_a, work_b, key, unit, rows] = array(v)?;
    let id = id.as_str().ok_or("id")?;
    let leaf = catalog().items.get(id).ok_or("target")?;
    let (metric, op, limit, u) = leaf.check;
    task(work_a)?;
    if work_a != work_b
        || key != metric
        || unit != u
        || *reference != json!(intents()[leaf.family].reference)
    {
        return Err("matched_work".into());
    }
    let group = rows.as_array().ok_or("samples")?;
    if group.is_empty() || group.len() > 4096 {
        return Err("size".into());
    }
    let mut low = [[u64::MAX; 5]; 2];
    let mut high = [[0; 5]; 2];
    let mut worst = limit;
    for (i, row) in group.iter().enumerate() {
        let [index, first, measured, a, b] = array(row)?;
        if index != i || first != (i % 2) {
            return Err("pair_order".into());
        }
        let x = integer(measured)?;
        if i == 0
            || match op {
                "le" => x > worst,
                "ge" => x < worst,
                "eq" => x != limit,
                _ => false,
            }
        {
            worst = x
        }
        for (side, costs) in [a, b].iter().enumerate() {
            for (k, part) in array::<5>(costs)?.iter().enumerate() {
                let value = integer(part)?;
                low[side][k] = low[side][k].min(value);
                high[side][k] = high[side][k].max(value);
            }
        }
    }
    let mut spread = 0u128;
    for side in 0..=1 {
        for k in [2, 3] {
            let bottom = low[side][k];
            if bottom == 0 {
                return Err("zero_sample".into());
            }
            let delta = u128::from(high[side][k] - bottom) * 10000;
            spread = spread.max(delta.div_ceil(u128::from(bottom)));
        }
    }
    let err = u64::try_from(spread).unwrap_or(u64::MAX);
    let subject = hash(&serde_json::to_vec(&(id, reference, work_a))?);
    Ok(json!([
        id,
        test,
        subject,
        [metric, worst, unit],
        group.len(),
        err,
        low[0],
        high[1]
    ]))
}

pub fn reduce(batches: &Value) -> Result<Value> {
    let v = batches.as_array().ok_or("batches")?;
    if v.is_empty() || v.len() > catalog().items.len() {
        return Err("batches".into());
    }
    v.iter()
        .map(batch)
        .collect::<Result<Vec<_>>>()
        .map(Value::Array)
}

#[cfg(test)]
pub fn sample(id: &str, test: &str) -> Value {
    let leaf = &catalog().items[id];
    let (metric, _, limit, unit) = leaf.check;
    let task = json!([
        "1".repeat(64),
        "2".repeat(64),
        "3".repeat(64),
        "arm64_apple",
        "warm"
    ]);
    let pairs: Vec<_> = (0..31)
        .map(|i| {
            json!([
                i,
                i % 2,
                limit,
                [5, 512, 100, 4096, 0],
                [1, 64, 90, 4096, 0]
            ])
        })
        .collect();
    json!([
        id,
        test,
        intents()[leaf.family].reference,
        task,
        task,
        metric,
        unit,
        pairs
    ])
}

#[test]
fn no_freeform_aggregate_or_unmatched_pair() {
    let data = sample(
        "wtn-zyme#feature_index.symbol_origin",
        "wtn-zyme/tests/x.rs",
    );
    let ok = batch(&data).unwrap();
    assert_eq!(ok[4], 31);
    assert_eq!(ok[5], 0);
    assert!(batch(&ok).is_err());
    for (path, v) in [
        ("/2/0", json!("wtn#reconcile")),
        ("/4/3", json!("arm64_linux")),
        ("/4/2", json!("b".repeat(64))),
        ("/4/4", json!("cold")),
        ("/7/13/1", json!(0)),
        ("/7/1/0", json!(0)),
        ("/7/1/3/2", json!(0)),
        ("/7/3/4/3", json!(-1)),
        ("/7/4/2", json!(true)),
    ] {
        let mut bad = data.clone();
        *bad.pointer_mut(path).unwrap() = v;
        assert!(batch(&bad).is_err(), "{path}");
    }
    let mut bad = data.clone();
    bad[7][10][2] = json!(1);
    assert_eq!(batch(&bad).unwrap()[3][1], 1);
    bad[7][3][3][2] = json!(104);
    assert_eq!(batch(&bad).unwrap()[5], 400);
    bad[7][2][4][4] = json!(1);
    assert_eq!(batch(&bad).unwrap()[7][4], 1);
}
