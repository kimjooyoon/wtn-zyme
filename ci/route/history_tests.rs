use crate::history::select;
use serde_json::{Value, json};

const NOW: u64 = 1_735_689_600;
const CHECK: &str = "native/check";
const ARM: &str = "native/arm64";
const SHA: &str = "1234567890123456789012345678901234567890";

fn run(id: u64, branch: &str, workflow: u8, conclusion: &str) -> Value {
    json!({
        "id":id, "head_branch":branch, "path":format!(".github/workflows/{workflow}.yml"),
        "event":"push", "conclusion":conclusion, "head_sha":"b".repeat(40),
        "created_at":"2024-12-31T23:57:30Z"
    })
}

fn mixed() -> Value {
    let mut list = json!({"workflow_runs":[
        run(12, CHECK, 2, "success"),
        run(11, ARM, 1, "success"),
        run(10, CHECK, 1, "success"),
        run(9, CHECK, 2, "failure"),
        run(8, CHECK, 2, "success"),
        run(7, ARM, 2, "success"),
        run(6, CHECK, 2, "success"),
        run(5, "main", 0, "cancelled")
    ]});
    list["workflow_runs"][4]["event"] = json!("pull_request");
    list["workflow_runs"][6]["head_sha"] = json!(SHA);
    list
}

#[test]
fn native_branches_share_the_queue_but_only_check_returns_a_prior_sha() {
    let list = mixed();
    let ids = vec![11, 9, 6];
    let expected = Some((Some(SHA.to_owned()), ids.clone()));
    assert_eq!(select(&list, CHECK, 12, NOW), expected);
    assert_eq!(select(&list, ARM, 12, NOW), Some((None, ids)));
}

#[test]
fn prior_sha_is_independent_of_queue_age() {
    let mut list = mixed();
    list["workflow_runs"][6]["created_at"] = json!("2024-12-31T23:00:00Z");
    let expected = Some((Some(SHA.to_owned()), vec![11, 9]));
    assert_eq!(select(&list, CHECK, 12, NOW), expected);
}

#[test]
fn invalid_first_success_does_not_promote_an_older_sha() {
    let mut list = mixed();
    list["workflow_runs"]
        .as_array_mut()
        .unwrap()
        .push(run(4, CHECK, 2, "success"));
    for bad in ["invalid".to_owned(), "A".repeat(40), "a".repeat(41)] {
        list["workflow_runs"][6]["head_sha"] = json!(bad);
        assert_eq!(
            select(&list, CHECK, 12, NOW),
            Some((None, vec![11, 9, 6, 4]))
        );
    }
}

#[test]
fn filter_before_six_and_keep_the_first_success_beyond_the_cap() {
    let mut list = json!({"workflow_runs":[
        run(12, CHECK, 2, "success"),
        run(11, ARM, 2, "failure"),
        run(10, CHECK, 2, "failure"),
        run(9, ARM, 1, "success"),
        run(8, CHECK, 2, "failure"),
        run(7, ARM, 1, "cancelled"),
        run(6, CHECK, 2, "failure"),
        run(5, ARM, 1, "success"),
        run(4, CHECK, 2, "failure"),
        run(3, CHECK, 2, "success")
    ]});
    list["workflow_runs"][9]["head_sha"] = json!(SHA);
    let result = select(&list, CHECK, 12, NOW).unwrap();
    assert_eq!(result, (Some(SHA.to_owned()), vec![10, 9, 8, 7, 6, 5]));
}

#[test]
fn main_requires_its_own_push_workflow_and_age_strictly_below_one_hour() {
    let mut list = json!({"workflow_runs":[
        run(12, "main", 0, "success"),
        run(11, CHECK, 2, "success"),
        run(10, "main", 1, "success"),
        run(9, "main", 0, "success"),
        run(8, "main", 0, "failure"),
        run(7, "main", 0, "cancelled"),
        run(6, "main", 0, "success"),
        run(5, "main", 0, "success")
    ]});
    let rows = &mut list["workflow_runs"];
    rows[3]["event"] = json!("pull_request");
    rows[5]["created_at"] = json!("2024-12-31T23:00:01Z");
    rows[6]["created_at"] = json!("2024-12-31T23:00:00Z");
    rows[7]["created_at"] = json!("2024-12-31T22:59:59Z");
    assert_eq!(select(&list, "main", 12, NOW), Some((None, vec![8, 7])));
}
