use super::{LINUX, clock::utc, lane};
use serde_json::{Value, json};

pub(super) fn recent<'a>(runs: &'a Value, pin: &str, own: u64, now: u64) -> Option<&'a Value> {
    let run = runs["workflow_runs"].as_array()?.iter().find(|r| {
        r["event"] == "push" && r["head_branch"] == "main" && r["path"] == ".github/workflows/0.yml"
    })?;
    let id = run["id"].as_u64()?;
    let at = utc(run["created_at"].as_str()?)?;
    (id > 0
        && id < own
        && run["head_sha"] == pin
        && crate::span::revision(pin)
        && run["status"] == "completed"
        && run["conclusion"] == "success"
        && now.checked_sub(at)? < lane::limit("window_s"))
    .then_some(run)
}

pub(super) fn matched(run: &Value, pin: &str, own: u64, now: u64, jobs: &Value) -> Option<Value> {
    let all = jobs["jobs"].as_array()?;
    if jobs["total_count"] != all.len() || all.len() > 30 {
        return None;
    }
    let mut found = all.iter().filter(|j| j["name"] == "z0");
    let job = found.next()?;
    let time = |v: &Value| utc(v.as_str()?);
    let finish = time(&job["completed_at"])?;
    let done = time(&run["updated_at"])?;
    if found.next().is_some()
        || job["run_id"] != run["id"]
        || job["run_attempt"] != run["run_attempt"]
        || job["head_sha"] != run["head_sha"]
        || job["status"] != "completed"
        || job["conclusion"] != "success"
        || job["labels"] != json!([LINUX])
        || job["runner_name"].as_str()?.is_empty()
        || job["steps"].as_array()?.is_empty()
        || finish > done
        || done > now
    {
        return None;
    }
    let scope = json!([pin, own, now]);
    let sample = json!([
        run["head_sha"],
        run["id"],
        run["run_attempt"],
        job["id"],
        LINUX,
        time(&run["created_at"])?,
        time(&job["created_at"])?,
        time(&job["started_at"])?,
        finish
    ]);
    let advice = lane::select(&scope, &sample)?;
    (advice[5] == LINUX).then(|| json!([[55, 10, scope, sample], advice]))
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOW: u64 = 1704067800;
    fn sources() -> (Value, Value) {
        let pin = "a".repeat(40);
        let main = json!({"event":"push","head_branch":"main","path":".github/workflows/0.yml","status":"completed","conclusion":"success","head_sha":pin,
            "id":14,"run_attempt":1,"created_at":"2024-01-01T00:00:04Z","updated_at":"2024-01-01T00:09:00Z"});
        let check = json!({"event":"push","head_branch":"native/check","path":".github/workflows/2.yml","conclusion":"success","head_sha":pin,"id":12,
            "created_at":"2023-12-31T23:57:00Z"});
        let job = json!({"id":45,"name":"z0","run_id":14,"run_attempt":1,"head_sha":pin,"status":"completed","conclusion":"success","labels":[LINUX],
            "runner_name":"arm","steps":[{}],"created_at":"2024-01-01T00:00:20Z","started_at":"2024-01-01T00:00:25Z","completed_at":"2024-01-01T00:08:59Z"});
        (
            json!({"workflow_runs":[main,check]}),
            json!({"total_count":1,"jobs":[job]}),
        )
    }

    #[test]
    fn only_the_fully_verified_main_can_answer_check() {
        let (history, jobs) = sources();
        let pin = "a".repeat(40);
        let main = recent(&history, &pin, 20, NOW).unwrap();
        let proof = matched(main, &pin, 20, NOW, &jobs).unwrap();
        assert_eq!(proof[1], json!([55, 10, 0, 5, 596, LINUX, false, false]));
        let mut calls = Vec::new();
        let path = crate::decide(
            "native/check",
            (20, 1),
            || NOW,
            &history,
            |id| {
                calls.push(id);
                Some(jobs.clone())
            },
        );
        assert_eq!(calls, [14]);
        assert_eq!(
            path,
            (
                Some(pin.clone()),
                LINUX.to_string(),
                "verified_main.14".to_owned()
            )
        );
        assert!(recent(&history, &pin, 14, NOW).is_none());
        assert!(recent(&history, &pin, 20, NOW + 3004).is_none());
        assert!(recent(&history, &"e".repeat(40), 20, NOW).is_none());
        for (k, value) in [
            ("status", "in_progress"),
            ("conclusion", "failure"),
            ("event", "pull_request"),
            ("path", ".github/workflows/1.yml"),
        ] {
            let mut v = history.clone();
            v["workflow_runs"][0][k] = json!(value);
            assert!(recent(&v, &pin, 20, NOW).is_none());
        }
    }

    #[test]
    fn invalid_or_slow_release_cannot_retarget_the_check() {
        let (history, jobs) = sources();
        let pin = "a".repeat(40);
        let m = recent(&history, &pin, 20, NOW).unwrap();
        for (k, value) in [
            ("id", json!(0)),
            ("name", json!("l0")),
            ("labels", json!(["macos-15"])),
            ("status", json!("queued")),
            ("conclusion", json!("cancelled")),
            ("head_sha", json!("e".repeat(40))),
            ("runner_name", json!("")),
            ("steps", json!([])),
            ("run_id", json!(10)),
            ("run_attempt", json!(2)),
            ("started_at", json!("2024-01-01T00:02:20Z")),
            ("completed_at", json!("2024-01-01T00:09:01Z")),
        ] {
            let mut j = jobs.clone();
            j["jobs"][0][k] = value;
            assert!(matched(m, &pin, 20, NOW, &j).is_none(), "{k}");
        }
        let mut dup = jobs.clone();
        dup["total_count"] = json!(2);
        assert!(matched(m, &pin, 20, NOW, &dup).is_none());
        dup["jobs"]
            .as_array_mut()
            .unwrap()
            .push(jobs["jobs"][0].clone());
        assert!(matched(m, &pin, 20, NOW, &dup).is_none());
        let mut calls = Vec::new();
        let (prior, _, reason) = crate::decide(
            "native/check",
            (20, 1),
            || NOW,
            &history,
            |id| {
                calls.push(id);
                Some(dup.clone())
            },
        );
        assert_eq!(calls, [14, 12]);
        assert_eq!(prior, Some(pin));
        assert_eq!(reason, "preferred");
    }

    #[test]
    fn fallback_keeps_the_lookup_budget_and_the_native_lane() {
        let (mut history, _) = sources();
        for id in (1..12).rev() {
            let mut run = history["workflow_runs"][1].clone();
            run["id"] = json!(id);
            history["workflow_runs"].as_array_mut().unwrap().push(run);
        }
        for (branch, first) in [("native/check", 14), ("native/arm64", 12)] {
            let mut calls = Vec::new();
            let (prior, host, reason) = crate::decide(
                branch,
                (20, 1),
                || NOW,
                &history,
                |id| {
                    calls.push(id);
                    Some(json!({"jobs":[]}))
                },
            );
            assert_eq!(calls.len(), lane::limit("take") as usize);
            assert_eq!(calls[0], first);
            assert_eq!(prior.is_some(), branch == "native/check");
            assert_eq!(host, "macos-15");
            assert_eq!(reason, "preferred");
        }
    }
}
