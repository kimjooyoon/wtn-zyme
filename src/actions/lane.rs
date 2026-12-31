use serde_json::{Value, json};
use std::sync::OnceLock;
pub(crate) const LINUX: &str = "ubuntu-24.04-arm";
pub(crate) const PAIRED: &str = "native/check";
pub(crate) fn limit(field: &str) -> u64 {
    static POLICY: OnceLock<Value> = OnceLock::new();
    let policy = POLICY.get_or_init(|| {
        serde_json::from_slice(include_bytes!("../../ci/cost.json")).expect("cost")
    });
    policy["routing"]["auto"][field]
        .as_u64()
        .expect("route_limit")
}
fn number(v: &Value) -> Option<u64> {
    v.as_u64().filter(|n| (1..(1 << 53)).contains(n))
}
pub(crate) fn select(scope: &Value, sample: &Value) -> Option<Value> {
    let [checked, current, at] = scope.as_array()?.as_slice() else {
        return None;
    };
    let [sha, run, attempt, job, host, created, queued, start, end] = sample.as_array()?.as_slice()
    else {
        return None;
    };
    if !crate::span::revision(checked.as_str()?)
        || !crate::span::revision(sha.as_str()?)
        || !matches!(host.as_str(), Some(LINUX | "macos-15"))
    {
        return None;
    }
    let _ = (number(attempt)?, number(job)?);
    let prior = number(run)?;
    let owner = number(current)?;
    let now = number(at)?;
    let born = number(created)?;
    let wait = number(start)?.checked_sub(number(queued)?)?;
    if born > number(queued)? || number(start)? > number(end)? {
        return None;
    }
    let age = now.checked_sub(born)?;
    let reason = if checked != sha {
        1
    } else if prior >= owner || number(end)? > now {
        2
    } else if age >= limit("window_s") {
        3
    } else if host != LINUX {
        4
    } else if wait >= limit("queue_s") {
        5
    } else {
        0
    };
    Some(json!([
        55,
        10,
        reason,
        wait,
        age,
        if reason == 0 { Some(LINUX) } else { None },
        false,
        false
    ]))
}
