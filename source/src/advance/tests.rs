use super::*;
use remote::Run;
fn runs(lane: usize) -> Value {
    let r = json!({"id":17,"full_name":"kimjooyoon/wtn-zyme"});
    json!({"total_count":1,"workflow_runs":[{"head_branch":remote::BRANCHES[lane],"head_sha":sha(lane),"id":lane+1,"run_attempt":1,
        "event":"push","repository":r,"head_repository":r,"path":format!(".github/workflows/{}.yml",lane*2),
        "status":"completed","conclusion":"success"}]})
}
fn sha(lane: usize) -> String {
    if lane == 0 { "a" } else { "b" }.repeat(40)
}
fn test_run(n: usize) -> Run {
    Run::pick(&runs(n), n, &sha(n)).unwrap()
}

#[test]
fn neither_a_list_nor_a_missing_or_ambiguous_run_is_an_approval() {
    let mut list = runs(1);
    let decision =
        |v: &Value| remote::status(&[test_run(0), Run::pick(v, 1, &sha(1)).unwrap()]).unwrap();
    assert_eq!(
        decision(&list)["next"],
        json!(["wtn-zyme-source", 12, 1, 2])
    );
    assert_eq!(decision(&list)["eligible"], false);
    list["workflow_runs"][0]["status"] = json!("queued");
    assert!(Run::pick(&list, 1, &sha(1)).is_err());
    list["workflow_runs"][0]["conclusion"] = Value::Null;
    assert_eq!(decision(&list)["next"], json!(["wait"]));
    list["total_count"] = json!(2);
    assert!(Run::pick(&list, 1, &sha(1)).is_err());
    list["workflow_runs"]
        .as_array_mut()
        .unwrap()
        .push(runs(1)["workflow_runs"][0].clone());
    assert_eq!(decision(&list)["next"], json!(["inspect", "native/check"]));
    assert_eq!(
        decision(&runs(0))["hold"],
        json!([["native/check", "missing"]])
    );
    let mut v = runs(1);
    v["workflow_runs"][0]["head_repository"]["id"] = json!(18);
    assert!(Run::pick(&v, 1, &sha(1)).is_err());
    let mut v = runs(1);
    v["workflow_runs"][0]["run_attempt"] = json!(0);
    assert!(Run::pick(&v, 1, &sha(1)).is_err());
}

#[test]
fn artifact_identity_and_complete_page() {
    let r = test_run(1);
    let item = json!({"name":"z5-z0-1","id":99,"size_in_bytes":1024,"expired":false,
        "digest":format!("sha256:{}","e".repeat(64)),
        "workflow_run":{"id":r.id,"head_sha":r.sha,"head_branch":"native/check","repository_id":r.repo,"head_repository_id":r.repo}});
    let mut list = json!({"total_count":1,"artifacts":[item]});
    assert_eq!(archive::select(&r, &list).unwrap().1, 1024);
    for (k, v) in [
        ("expired", json!(true)),
        ("digest", json!("bad")),
        ("id", json!(0)),
        ("size_in_bytes", json!(1 << 23)),
    ] {
        let mut bad = list.clone();
        bad["artifacts"][0][k] = v;
        assert!(archive::select(&r, &bad).is_err());
    }
    let mut bad = list.clone();
    bad["artifacts"][0]["workflow_run"]["head_sha"] = json!(sha(0));
    assert!(archive::select(&r, &bad).is_err());
    list["total_count"] = json!(2);
    assert!(archive::select(&r, &list).is_err());
    list["artifacts"].as_array_mut().unwrap().push(item);
    assert!(archive::select(&r, &list).is_err());
    list["artifacts"][1]["id"] = json!(100);
    assert!(archive::select(&r, &list).is_err());
}

pub(super) fn proof(lane: usize, n: usize) -> Proof {
    let mut graph = Graph::default();
    graph.repos.insert("wtn".into(), "v1".into());
    graph.inventory.verified = (0..n).map(|i| format!("t{i}")).collect();
    Proof {
        source: test_run(lane).source(),
        artifact: json!([lane + 5]),
        pending: (n..n + 10).map(|i| format!("t{i}")).collect(),
        need: 10,
        total: 50,
        graph,
        controls: Value::Null,
        submitted: (0..n).map(|i| format!("t{i}")).collect(),
        stage_rows: 0,
    }
}

#[test]
fn a_successful_ledger_observation_is_not_a_submitted_feature() {
    let raw = json!({"rows":[[50,"rejected_state_changes",0,"B"]],"ledger":{"samples":[1,2,3]}});
    let mut b = proof(1, 0);
    (b.submitted, b.stage_rows) = inputs(Some(&serde_json::to_vec(&raw).unwrap())).unwrap();
    let a = proof(0, 0);
    let f = "wtn-zyme/tests/scope.rs";
    b.graph.data.files.insert(f.into());
    for id in &a.pending {
        b.graph.data.link(id, "checked_by", f);
    }
    let out = compare(&a, &b).unwrap();
    let e = &out["evidence"];
    assert_eq!(e["test_files"], 1);
    assert_eq!(e["linked"], 10);
    assert_eq!(e["stage_rows"], 1);
    assert_eq!(e["selected_missing"], 10);
    assert_eq!(e["selected_submitted"], 0);
    assert_eq!(e["first_missing"], "t0");
    assert_eq!(out["eligible"], false);
    b.submitted.extend(["t0".to_owned(), "outside".to_owned()]);
    let out = compare(&a, &b).unwrap();
    assert_eq!(out["evidence"]["selected_submitted"], 1);
    assert_eq!(out["evidence"]["submitted"], 2);
    assert_eq!(out["resolved"], 0);
}

#[test]
fn changes_are_measured_against_the_selected_ids() {
    let a = proof(0, 0);
    let mut b = proof(1, 10);
    assert_eq!(compare(&a, &b).unwrap()["eligible"], true);
    assert_eq!(compare(&a, &proof(1, 0)).unwrap()["resolved"], 0);
    assert_eq!(
        compare(&a, &proof(1, 9)).unwrap()["hold"],
        json!(["minimum", "pending"])
    );
    b.graph.inventory.verified.remove("t1");
    b.graph.inventory.verified.insert("t20".into());
    assert_eq!(compare(&a, &b).unwrap()["hold"], json!(["pending"]));
    let mut b = proof(1, 10);
    b.graph.repos.insert("wtn".into(), "v2".into());
    assert_eq!(compare(&a, &b).unwrap()["hold"], json!(["review_pins"]));
    let mut b = proof(1, 10);
    b.graph.data.unresolved.insert((
        "wtn/Cargo.lock".into(),
        "revision".into(),
        "needs@v2".into(),
    ));
    assert_eq!(compare(&a, &b).unwrap()["hold"], json!(["new_revision"]));
    assert!(compare(&a, &a).is_err());
}

#[test]
fn bound_advance_is_paginated_and_has_no_network_or_authority() {
    let g = Graph {
        comparison: Some(compare(&proof(0, 0), &proof(1, 0)).unwrap()),
        ..Graph::default()
    };
    let r = g.ask(&json!(["work", "advance", 256])).unwrap();
    assert_eq!(r[3][0][0], "hold");
    assert_eq!(r[3][0][5], false);
    assert!(serde_json::to_vec(&r).unwrap().len() < 256);
}
