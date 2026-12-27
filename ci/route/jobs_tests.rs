use crate::jobs::observe;
use serde_json::{Value, json};
use std::slice::from_ref;

const NOW: u64 = 1_735_689_600;
const END: &str = "2025-01-01T00:00:00Z";
const MAC: &str = "macos-15";
const ARM: &str = "ubuntu-24.04-arm";

fn ago(lag: u32) -> String {
    let t = 3600 - lag;
    format!("2024-12-31T23:{:02}:{:02}Z", t / 60, t % 60)
}

fn job(label: &str, status: &str, end: &str, runner: &str, lag: u32) -> Value {
    json!({"name":"z1","labels":[label],"status":status,"conclusion":end,
        "runner_name":runner,"created_at":ago(lag),
        "started_at":(!runner.is_empty()).then_some(END),
        "completed_at":(status=="completed").then_some(END)})
}

fn expect(rows: &[Value], want: &str) {
    let doc = json!({"jobs":rows});
    assert_eq!(observe(&doc, NOW).map(|x| x.0), Some(want), "{doc}");
}

#[test]
fn original_routes() {
    for (label, status, end, runner, lag, want) in [
        (MAC, "completed", "cancelled", "", 902, "capacity"),
        (MAC, "completed", "cancelled", "", 20, "empty"),
        (MAC, "completed", "cancelled", "apple", 902, "empty"),
        (MAC, "queued", "", "", 121, "queue"),
        (MAC, "queued", "", "", 10, "empty"),
        (MAC, "completed", "failure", "apple", 1, "acquired"),
        (MAC, "completed", "success", "apple", 180, "queue"),
        (ARM, "completed", "success", "hosted", 500, "empty"),
    ] {
        expect(&[job(label, status, end, runner, lag)], want);
    }
}

#[test]
fn prior_run_job_pages_and_priority() {
    let capacity = json!({"name":"z1","labels":[MAC],"status":"completed","conclusion":"cancelled",
        "runner_name":null,"steps":[],"created_at":ago(270),"completed_at":ago(10)});
    let arm = json!({"name":"z0","labels":[ARM]});
    let queued =
        json!({"name":"z0","labels":[MAC],"status":"queued","steps":[],"created_at":ago(140)});
    let acquired = job(MAC, "completed", "success", "apple", 8);
    expect(&[], "empty");
    expect(from_ref(&capacity), "capacity");
    expect(from_ref(&arm), "empty");
    expect(from_ref(&queued), "queue");
    expect(&[arm, acquired.clone(), queued.clone()], "queue");
    expect(&[queued.clone(), capacity.clone()], "capacity");
    expect(&[capacity, queued, acquired], "capacity");
}

#[test]
fn exact_two_minutes_on_each_clock() {
    for (lag, queued, failed, started) in [
        (119, "empty", "empty", "acquired"),
        (120, "queue", "capacity", "queue"),
    ] {
        expect(&[job(MAC, "queued", "", "", lag)], queued);
        let mut failure = job(MAC, "completed", "failure", "", 270);
        failure["completed_at"] = json!(ago(270 - lag));
        expect(&[failure], failed);
        let mut success = job(MAC, "completed", "success", "apple", 270);
        success["started_at"] = json!(ago(270 - lag));
        expect(&[success], started);
    }
}

#[test]
fn assigned_cancellations_and_other_names_do_not_override_acquired() {
    let mut ok = job(MAC, "completed", "success", "apple", 1);
    ok["name"] = json!("z7");
    ok["labels"] = json!(["other", MAC]);
    let assigned = job(MAC, "completed", "cancelled", "apple", 902);
    let mut steps = job(MAC, "completed", "cancelled", "", 902);
    steps["steps"] = json!([{"name":"checkout"}]);
    let mut unrelated = job(MAC, "completed", "failure", "", 902);
    unrelated["name"] = json!("z8");
    expect(&[assigned, steps, unrelated, ok.clone()], "acquired");
    expect(&[ok, job(MAC, "queued", "", "", 119)], "empty");
}
#[test]
fn unassigned_wait_and_start_latency_are_distinct_from_runtime() {
    let mut delayed = job(MAC, "completed", "success", "runner", 700);
    delayed["id"] = json!(99);
    delayed["started_at"] = json!(ago(397));
    let jobs = json!({"jobs":[delayed]});
    assert_eq!(observe(&jobs, NOW), Some(("queue", Some((Some(99), 303)))));
}
