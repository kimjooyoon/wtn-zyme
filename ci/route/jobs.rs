use super::clock::utc;
use serde_json::Value;

fn optional_text(value: &Value) -> Option<&str> {
    match value {
        Value::Null => Some(""),
        _ => value.as_str(),
    }
}

type Witness = Option<(Option<u64>, u64)>;
pub(super) fn missed(payload: &Value, run: u64, attempt: u64, now: u64) -> Option<(u64, u64)> {
    let rows = payload.get("jobs")?.as_array()?;
    let window = super::policy_number("window_s");
    let valid = rows.iter().filter(|job| {
        job["run_id"] == run
            && job["run_attempt"] == attempt
            && job["id"].as_u64().is_some_and(|x| x > 0)
            && job["completed_at"]
                .as_str()
                .and_then(utc)
                .and_then(|end| now.checked_sub(end))
                .is_some_and(|age| age < window)
    });
    match scan(valid, now)? {
        ("capacity", Some((Some(id), seconds))) => Some((id, seconds)),
        _ => None,
    }
}

pub(super) fn observe(payload: &Value, now: u64) -> Option<(&'static str, Witness)> {
    scan(payload["jobs"].as_array()?.iter(), now)
}

fn scan<'a>(rows: impl Iterator<Item = &'a Value>, now: u64) -> Option<(&'static str, Witness)> {
    let mut capacity = None;
    let mut queue = None;
    let mut acquired = None;
    let threshold = super::policy_number("queue_s");
    let mut seen = false;
    let mut assigned = true;
    for job in rows {
        let mut mac = false;
        for label in job["labels"].as_array()? {
            mac |= label.as_str()? == "macos-15";
        }
        if !mac || !matches!(job["name"].as_str()?.as_bytes(), [b'z', b'0'..=b'7']) {
            continue;
        }
        let runner = !optional_text(&job["runner_name"])?.is_empty();
        let unbound = !runner && (job["steps"].is_null() || job["steps"].as_array()?.is_empty());
        let conclusion = optional_text(&job["conclusion"])?;
        if conclusion == "cancelled" && !unbound {
            continue;
        }

        let status = job["status"].as_str()?;
        let created = utc(job["created_at"].as_str()?)?;
        let witness = |end: u64| (job["id"].as_u64(), end.saturating_sub(created));
        let stop = match &job["completed_at"] {
            Value::Null => now,
            time => utc(time.as_str()?)?,
        };
        if unbound && witness(stop).1 >= threshold {
            if status == "completed" && matches!(conclusion, "failure" | "cancelled") {
                capacity = Some(witness(stop));
            }
            if status == "queued" {
                queue = Some(witness(stop));
            }
        }
        if !job["started_at"].is_null() {
            let observed = witness(utc(job["started_at"].as_str()?)?);
            if observed.1 >= threshold {
                queue = Some(observed);
            } else if runner {
                acquired = Some(observed);
            }
        }
        seen = true;
        assigned &= runner;
    }
    Some(if capacity.is_some() {
        ("capacity", capacity)
    } else if queue.is_some() {
        ("queue", queue)
    } else if seen && assigned {
        ("acquired", acquired)
    } else {
        ("empty", None)
    })
}
