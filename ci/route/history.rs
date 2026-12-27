use super::clock::utc;
use serde_json::Value;

pub(super) fn select(
    payload: &Value,
    branch: &str,
    own: u64,
    now: u64,
) -> Option<(Option<String>, Vec<u64>)> {
    let native = match branch {
        "native/check" | "native/arm64" => true,
        "main" => false,
        _ => return None,
    };
    let mut seek_prior = branch == "native/check";
    let mut prior = None;
    let take = super::policy_number("take") as usize;
    let window = super::policy_number("window_s");
    let mut recent = Vec::with_capacity(take.min(30));
    for run in payload.get("workflow_runs")?.as_array()? {
        let path = match (native, run["head_branch"].as_str()) {
            (true, Some("native/check")) => ".github/workflows/2.yml",
            (true, Some("native/arm64")) => ".github/workflows/1.yml",
            (false, Some("main")) => ".github/workflows/0.yml",
            _ => continue,
        };
        if run["event"] != "push" || run["path"] != path {
            continue;
        }
        let id = run["id"].as_u64()?;
        if id == 0 {
            return None;
        }
        if id == own {
            continue;
        }
        if seek_prior && run["head_branch"] == "native/check" && run["conclusion"] == "success" {
            seek_prior = false;
            prior = run["head_sha"]
                .as_str()
                .filter(|s| {
                    s.len() == 40
                        && s.bytes()
                            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
                })
                .map(str::to_owned);
        }
        let created = utc(run["created_at"].as_str()?)?;
        if recent.len() < take && now.saturating_sub(created) < window && !recent.contains(&id) {
            recent.push(id);
        }
    }
    Some((prior, recent))
}
