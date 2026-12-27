use super::decide;
use serde_json::{Value, json};

const NOW: u64 = 1_704_067_500;
const SHA: &str = "1234567890123456789012345678901234567890";
const MAC: &str = "macos-15";
const ARM: &str = "ubuntu-24.04-arm";

fn run(id: u64, branch: &str, workflow: u8, end: &str) -> Value {
    let created = if branch == "main" {
        "2024-01-01T00:00:00Z"
    } else {
        "2024-01-01T00:02:30Z"
    };
    json!({"id":id,"event":"push","head_branch":branch,"head_sha":"b".repeat(40),
        "path":format!(".github/workflows/{workflow}.yml"),"conclusion":end,
        "created_at":created})
}

#[test]
fn native_queue_stops_after_empty_and_only_check_uses_a_prior_sha() {
    let mut history = json!({"workflow_runs":[
        run(12,"native/check",2,"success"),run(11,"native/arm64",1,"success"),
        run(10,"native/check",1,"success"),run(9,"native/check",2,"failure"),
        run(8,"native/check",2,"success"),run(7,"native/arm64",2,"success"),
        run(6,"native/check",2,"success")
    ]});
    history["workflow_runs"][4]["event"] = json!("pull_request");
    for (branch, sha, prior) in [
        ("native/check", SHA, Some(SHA.to_owned())),
        ("native/arm64", SHA, None),
        ("native/check", "invalid", None),
    ] {
        history["workflow_runs"][6]["head_sha"] = json!(sha);
        let mut calls = Vec::new();
        let result = decide(
            branch,
            12,
            || NOW,
            &history,
            |id| {
                calls.push(id);
                Some(match id {
                    11 => json!({"jobs":[{"name":"z0","labels":[ARM]}]}),
                    9 => json!({"jobs":[{"name":"z0","labels":[MAC],"status":"queued",
                    "runner_name":null,"steps":[],"created_at":"2024-01-01T00:02:40Z"}]}),
                    _ => panic!("unexpected lookup {id}"),
                })
            },
        );
        assert_eq!(calls, [11, 9]);
        assert_eq!(result, (prior, ARM.into(), "queue.9".into()));
    }
}

#[test]
fn acquisition_capacity_and_unavailable_jobs_all_stop_at_seven() {
    let acquired = json!({"jobs":[{"name":"z1","labels":[MAC],"status":"completed",
        "conclusion":"success","runner_name":"apple","created_at":"2024-01-01T00:03:00Z",
        "started_at":"2024-01-01T00:03:01Z","completed_at":"2024-01-01T00:04:50Z"}]});
    let capacity = json!({"jobs":[{"name":"z1","labels":[MAC],"status":"completed",
        "conclusion":"cancelled","runner_name":null,"steps":[],
        "created_at":"2024-01-01T00:00:30Z","completed_at":"2024-01-01T00:04:50Z"}]});
    for (jobs, end, host, reason) in [
        (Some(acquired), "success", MAC, "acquired.7"),
        (Some(capacity), "cancelled", ARM, "capacity.7"),
        (None, "success", ARM, "jobs_unavailable"),
    ] {
        let history = json!({"workflow_runs":[run(7,"main",0,end),run(6,"main",0,"success")]});
        let mut calls = Vec::new();
        let result = decide(
            "main",
            12,
            || NOW,
            &history,
            |id| {
                calls.push(id);
                jobs.clone()
            },
        );
        assert_eq!(calls, [7]);
        assert_eq!(result, (None, host.into(), reason.into()));
    }
}

#[test]
fn empty_pages_exhaust_history_before_preferring_mac() {
    let history = json!({"workflow_runs":[run(11,"native/arm64",1,"success"),
        run(9,"native/check",2,"failure")]});
    let mut calls = Vec::new();
    let result = decide(
        "native/check",
        12,
        || NOW,
        &history,
        |id| {
            calls.push(id);
            Some(json!({"jobs":[]}))
        },
    );
    assert_eq!(calls, [11, 9]);
    assert_eq!(result, (None, MAC.into(), "preferred".into()));
}

#[test]
fn no_prior_run_prefers_mac_without_a_job_lookup() {
    for (branch, workflow) in [("native/check", 2), ("native/arm64", 1), ("main", 0)] {
        for runs in [json!([]), json!([run(12, branch, workflow, "success")])] {
            let history = json!({"workflow_runs":runs});
            let result = decide(
                branch,
                12,
                || NOW,
                &history,
                |id| panic!("unexpected lookup {id}"),
            );
            assert_eq!(result, (None, MAC.into(), "preferred".into()));
        }
    }
}
#[test]
fn waiting_time_includes_the_job_lookup() {
    let page = json!({"workflow_runs":[run(7,"main",0,"success")]});
    let mut clock = [NOW, NOW + 2].into_iter();
    let result = decide(
        "main",
        12,
        || clock.next().unwrap(),
        &page,
        |_| {
            Some(json!({
                "jobs":[{"name":"z0","labels":[MAC],"status":"queued","steps":[],"created_at":"2024-01-01T00:03:01Z"}]
            }))
        },
    );
    assert_eq!(result, (None, ARM.into(), "queue.7".into()));
}
