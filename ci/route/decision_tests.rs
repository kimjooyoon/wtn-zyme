use super::decide;
use serde_json::{Value, json};

const NOW: u64 = 1_704_067_500;
const SHA: &str = "1234567890123456789012345678901234567890";
const MAC: &str = "macos-15";
const ARM: &str = "ubuntu-24.04-arm";

#[test]
fn paired_push_pins_only_previous_success_without_reusing_runner_observations() {
    use super::{paired_push, policy};
    let mut prior = run(8, "native/check", 2, "success");
    prior["head_sha"] = json!(SHA);
    let history = json!({"workflow_runs":[run(12,"native/check",2,"success"),run(11,"native/check",2,"failure"),run(10,"main",0,"success"),run(9,"native/arm64",1,"success"),prior]});
    for elapsed in [0, 3599, 3600, 86400] {
        let v = policy("auto", || {
            paired_push("native/check", "push", &history, 12, NOW + elapsed)
        })
        .unwrap();
        assert_eq!(v, (Some(SHA.to_owned()), ARM.into(), "paired_push".into()));
    }
    for (branch, event) in [
        ("main", "push"),
        ("native/arm64", "push"),
        ("native/check", "workflow_dispatch"),
        ("native/check", "pull_request"),
        ("native/check", ""),
    ] {
        assert!(paired_push(branch, event, &history, 12, NOW).is_none());
    }
    for bad in [
        Value::Null,
        json!({"workflow_runs":[]}),
        json!({"workflow_runs":[run(4,"native/check",2,"failure")]}),
    ] {
        assert_eq!(
            paired_push("native/check", "push", &bad, 12, NOW),
            Some((None, ARM.into(), "paired_push".into()))
        );
    }
}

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
            (12, 1),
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
fn full_rerun_uses_only_a_recent_unassigned_previous_mac_attempt() {
    let page = json!({"jobs":[{"id":123,"run_id":12,"run_attempt":2,"name":"z0","labels":[MAC],
        "runner_name":"","steps":[],"status":"completed","conclusion":"cancelled",
        "created_at":"2023-12-31T23:49:58Z","started_at":"2023-12-31T23:49:58Z",
        "completed_at":"2024-01-01T00:05:00Z"}]});
    let mut history = json!({"workflow_runs":[run(12,"native/check",2,"failure"),run(11,"native/check",2,"success")]});
    history["workflow_runs"][1]["head_sha"] = json!(SHA);
    let mut calls = vec![];
    let decision = decide(
        "native/check",
        (12, 3),
        || NOW,
        &history,
        |id| {
            calls.push(id);
            Some(page.clone())
        },
    );
    assert_eq!(calls, [12]);
    assert_eq!(
        decision,
        (Some(SHA.into()), ARM.into(), "capacity.12.2".into())
    );
    let missed = crate::jobs::missed;
    assert_eq!(missed(&page, 12, 2, NOW + 3599), Some((123, 902)));
    assert_eq!(missed(&page, 12, 2, NOW + 3600), None);
    assert_eq!(missed(&page, 12, 2, NOW - 1), None);
    for (key, val) in [
        ("run_id", json!(11)),
        ("run_attempt", json!(1)),
        ("runner_name", json!("mac")),
        ("labels", json!([ARM])),
        ("steps", json!([{}])),
        ("id", json!(0)),
        ("status", json!("queued")),
        ("created_at", json!("2024-01-01T00:03:01Z")),
    ] {
        let mut other = page.clone();
        other["jobs"][0][key] = val;
        assert_eq!(missed(&other, 12, 2, NOW), None, "{key}");
    }
}

#[test]
fn retries_share_the_registered_lookup_budget_without_reusing_success() {
    let history = json!({"workflow_runs":(1..=12).rev().map(|id|run(id,"main",0,"success")).collect::<Vec<_>>()});
    let mut calls = vec![];
    let choice = decide(
        "main",
        (12, 2),
        || NOW,
        &history,
        |id| {
            calls.push(id);
            Some(json!({"jobs":[]}))
        },
    );
    assert_eq!(calls, [12, 11, 10, 9, 8, 7]);
    assert_eq!(choice, (None, MAC.into(), "preferred".into()));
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
            (12, 1),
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
        (12, 1),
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
                (12, 1),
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
        (12, 1),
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

#[test]
fn main_uses_shared_mac_wait_without_importing_a_revision_or_a_success() {
    let mut history = json!({"workflow_runs":[run(13,"main",0,"success"),
        run(12,"native/check",0,"failure"),run(11,"native/check",2,"success"),
        run(10,"native/check",2,"success"),run(9,"native/arm64",1,"cancelled"),
        run(8,"main",0,"success")]});
    history["workflow_runs"][2]["event"] = json!("pull_request");
    let mut calls = vec![];
    let result = decide(
        "main",
        (13, 1),
        || NOW,
        &history,
        |id| {
            calls.push(id);
            Some(match id {
                10 => {
                    json!({"jobs":[{"name":"z0","labels":[MAC],"runner_name":"m","status":"completed",
                "created_at":"2024-01-01T00:02:30Z","started_at":"2024-01-01T00:02:31Z"}]})
                }
                9 => json!({"jobs":[{"name":"z0","labels":[MAC],"status":"completed",
                "runner_name":null,"steps":[],"conclusion":"cancelled","created_at":"2024-01-01T00:02:30Z",
                "completed_at":"2024-01-01T00:04:30Z"}]}),
                8 => json!({"jobs":[]}),
                _ => panic!("unexpected lookup {id}"),
            })
        },
    );
    assert_eq!(result, (None, ARM.into(), "capacity.9".into()));
    assert_eq!(calls, [10, 9]);
}

#[test]
fn mixed_queue_bounds_lookups_and_keeps_main_evidence() {
    let rows: Vec<_> = (1..=12)
        .rev()
        .map(|id| {
            if id % 2 == 0 {
                run(id, "main", 0, "success")
            } else {
                run(id, "native/check", 2, "success")
            }
        })
        .collect();
    let mut history = json!({"workflow_runs":rows});
    history["workflow_runs"][1]["created_at"] = json!("2023-12-31T23:05:00Z");
    for limit in [false, true] {
        let mut calls = vec![];
        let result = decide(
            "main",
            (12, 1),
            || NOW,
            &history,
            |id| {
                calls.push(id);
                if id == 10 && !limit {
                    return Some(json!({"jobs":[{"name":"z1","labels":[MAC],
                "runner_name":"m","status":"completed","created_at":"2024-01-01T00:00:00Z",
                "started_at":"2024-01-01T00:00:02Z"}]}));
                }
                Some(json!({"jobs":[]}))
            },
        );
        assert_eq!(
            result,
            (
                None,
                MAC.into(),
                if limit { "preferred" } else { "acquired.10" }.into()
            )
        );
        assert_eq!(
            calls,
            if limit {
                vec![10, 9, 8, 7, 6, 5]
            } else {
                vec![10]
            }
        );
    }
}

#[test]
fn next_push_recovers_unassigned_mac_without_accepting_the_failed_revision() {
    let mut history = json!({"workflow_runs":[
        run(14,"native/check",2,""),run(13,"native/check",2,"failure"),
        run(12,"native/check",2,"success")
    ]});
    history["workflow_runs"][2]["head_sha"] = json!(SHA);
    let jobs = json!({"jobs":[
        {"name":"host","labels":[ARM],"status":"completed","conclusion":"success"},
        {"name":"z0","labels":[MAC],"id":31,"runner_name":"","steps":[],
         "status":"completed","conclusion":"cancelled",
         "created_at":"2024-01-01T00:02:45Z","started_at":"2024-01-01T00:02:45Z",
         "completed_at":"2024-01-01T00:17:47Z"},
        {"name":"l0","labels":[ARM],"status":"completed","conclusion":"skipped"}
    ]});
    let now = NOW + 900;
    assert_eq!(
        crate::jobs::observe(&jobs, now),
        Some(("capacity", Some((Some(31), 902))))
    );
    for (runner, host, reason) in [("", ARM, "capacity.13"), ("acquired", MAC, "preferred")] {
        let mut page = jobs.clone();
        page["jobs"][1]["runner_name"] = json!(runner);
        let result = decide(
            "native/check",
            (14, 1),
            || now,
            &history,
            |id| {
                Some(match id {
                    13 => page.clone(),
                    12 => json!({"jobs":[]}),
                    _ => panic!("unexpected lookup {id}"),
                })
            },
        );
        assert_eq!(result, (Some(SHA.to_owned()), host.into(), reason.into()));
    }
}
