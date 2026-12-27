use super::{Value, json};

type Counts = [u64; 8];

fn split(row: &Value) -> Option<Counts> {
    let row = row.as_object()?;
    if row.len() != 13 || row.get("v")? != 1 || row.get("use")? != "unverified" {
        return None;
    }
    let read = |k: &str| row.get(k)?.as_u64();
    let both = read("both")?;
    let [a, b] = row.get("by_sale")?.as_array()?.as_slice() else {
        return None;
    };
    let first = a.as_u64()?.checked_sub(both)?;
    let second = b.as_u64()?.checked_sub(both)?;
    let partial = first.checked_add(second)?;
    let neither = read("neither")?;
    let unknown = read("unknown")?;
    let failed = read("failed")?;
    let invalid = read("invalid")?;
    let void = read("void")?;
    let right = both
        .checked_add(partial)?
        .checked_add(neither)?
        .checked_add(unknown)?;
    let runs = right.checked_add(failed)?;
    runs.checked_add(invalid)?.checked_add(void)?;
    (read("right_with_read")? == both
        && read("partial")? == partial
        && read("right")? == right
        && read("runs")? == runs)
        .then_some([both, first, second, neither, unknown, failed, invalid, void])
}

pub(super) fn verify(groups: &Value, total: &Value) -> Option<Value> {
    let groups = groups.as_array().filter(|g| g.len() <= 512)?;
    let expected = split(total)?;
    let mut sum = [0u64; 8];
    for row in groups {
        for (i, n) in split(row)?.into_iter().enumerate() {
            sum[i] = sum[i].checked_add(n)?;
            if sum[i] > expected[i] {
                return None;
            }
        }
    }
    (sum == expected).then(|| {
        json!([
            62,
            17,
            groups.len(),
            sum[..5],
            sum[5..],
            "unverified",
            false
        ])
    })
}
