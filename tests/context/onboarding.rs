use super::*;

fn call(a: &mut Agent, args: Value) -> Value {
    a.tool(&json!({"call":"task","args":args,"remaining":16384,"take":64}))
}

#[test]
fn find_attaches_a_read_only_task_edge_and_preserves_exact_graph_authority() {
    let mut a = agent();
    let mut find =
        |args: Value| a.tool(&json!({"call":"find","args":args,"remaining":4096,"tokens":1024}));
    let target = json!({"call":"task","args":["needs","save_review"]});
    let exact = json!([1395, "exact_name", "save_review", target]);
    let terms = json!([1395, "terms", "save_review", target]);
    assert_eq!(find(json!(["save_review"]))["data"][0][0], 750);
    assert_eq!(find(json!(["?review save"]))["data"][1], terms);
    assert_eq!(find(json!([9, "save_review"]))["data"][0], exact);
    assert_eq!(find(json!(["match", "review save"]))["data"][0], terms);
    assert_eq!(
        find(json!(["match", "unknown937874"]))["data"],
        json!([[0, "unknown"]])
    );
    assert_eq!(
        find(json!(["review#save"]))["data"],
        json!([[0, "unknown"]])
    );
    assert_eq!(
        find(json!(["guard", "save_review", "available"]))["data"][0][2],
        "unknown"
    );
    assert_eq!(find(json!(["COMPARE"]))["data"][0][3], "call");
    assert_eq!(
        find(json!(["match", "compare"]))["data"][0][1],
        "exact_name"
    );
    assert!(find(json!([9, "review#save"]))["fault"].is_string());
    assert!(find(json!([9, "save_review", 0]))["fault"].is_string());
    let rows = a.tool(&json!({"q":"?save_review","remaining":4096}))["data"].clone();
    assert_eq!(rows[0][0], 750);
    assert_eq!(rows[1], exact);
    assert_eq!(a.tool(&rows[1][3])["data"][0][0], "plan");
    let plan = call(&mut a, json!(["show", "save_review"]))["data"][0].clone();
    let hit = a.tool(&json!({"call":"find","args":[9,plan]}));
    assert_eq!(
        hit["data"][0],
        json!([1395, "exact_plan", "save_review", target])
    );
    assert_eq!(call(&mut a, json!(["recent"]))["n"], 0);
    assert_eq!(a.tool(&json!({}))["data"], json!(["find"]));
}

#[test]
fn every_template_is_unique_and_reachable_from_find_without_name_guessing() {
    let mut a = agent();
    let mut request = json!({"call":"task","args":["catalog"]});
    let mut names = std::collections::BTreeSet::new();
    loop {
        request["remaining"] = json!(16384);
        request["tokens"] = json!(4096);
        let page = a.tool(&request);
        for item in page["data"].as_array().unwrap() {
            assert!(names.insert(item[0].as_str().unwrap().to_owned()));
        }
        if page["next"].is_null() {
            assert_eq!(page["n"], names.len());
            break;
        }
        request = page["next"].clone();
    }
    assert!(!names.is_empty());
    for name in names {
        let hit = a.tool(&json!({"call":"find","args":[9,name],"remaining":4096}));
        assert_eq!(
            hit["data"],
            json!([[1395,"exact_name",name,{"call":"task","args":["needs",name]}]])
        );
        let inspect = a.tool(&hit["data"][0][3]);
        assert_eq!(inspect["data"][0][0], "plan", "{name} {inspect}");
    }
    assert_eq!(call(&mut a, json!(["recent"]))["n"], 0);
}

#[test]
fn unused_tools_remain_searchable_without_listing_or_running_them() {
    let mut a = agent();
    assert_eq!(a.tool(&json!({}))["data"], json!(["find"]));
    let cold = call(&mut a, json!([]));
    assert_eq!(cold["n"], 1);
    assert_eq!(cold["data"][0][0], "match");
    let exact = call(&mut a, json!(["match", "save_review"]));
    assert_eq!(
        exact["data"][0],
        json!(["exact_name", "save_review", ["needs", "save_review"]])
    );
    assert!(
        call(&mut a, json!(["match", "review save"]))["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r[1] == "save_review" && r[0] == "terms")
    );
    assert_eq!(
        call(&mut a, json!(["match", "unregisteredxyz"]))["data"][0][0],
        "unknown"
    );
    assert!(call(&mut a, json!(["match", " "]))["fault"].is_string());
    assert!(call(&mut a, json!(["run", "unregisteredxyz", []]))["fault"].is_string());
    assert_eq!(call(&mut a, json!(["recent"]))["n"], 0);
    assert_eq!(a.tool(&json!({}))["data"], json!(["find"]));
    assert_eq!(a.tool(&json!({"q":"?tool_match","remaining":2048}))["n"], 1);
    assert_eq!(
        a.tool(&json!({"q":"?native_matrix","remaining":2048}))["n"],
        1
    );
    assert_eq!(
        a.tool(&json!({"q":"?advance_batch","remaining":2048}))["n"],
        1
    );
    assert_eq!(
        a.tool(&json!({"q":"?session_start","remaining":2048}))["n"],
        1
    );
}

#[test]
fn exact_plan_and_similar_pattern_cannot_substitute_for_each_other() {
    let mut a = agent();
    let mut plan = call(&mut a, json!(["show", "choice"]))["data"][0].clone();
    let same = call(&mut a, json!(["match", plan]));
    assert_eq!(
        same["data"][0],
        json!(["exact_plan", "choice", ["needs", "choice"]])
    );
    let need = call(&mut a, json!(["needs", plan]));
    assert_eq!(
        need["data"].as_array().unwrap().last(),
        Some(&same["data"][0])
    );
    plan[3] = json!([{"0":[9999]}]);
    let related = call(&mut a, json!(["match", plan]));
    assert!(
        related["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r[0] == "similar_shape" && r[1] == "choice")
    );
    assert_eq!(call(&mut a, json!(["recent"]))["n"], 0);
    assert!(call(&mut a, json!(["match", [1, 0, [], []]]))["fault"].is_string());
}

#[test]
fn bounded_session_activity_is_private_and_expires_without_counting_help() {
    let mut a = agent();
    let mut other = agent();
    assert!(call(&mut a, json!(["run", "choice", [25, 1]]))["fault"].is_null());
    assert_eq!(a.tool(&json!({}))["data"], json!(["find", "task"]));
    assert_eq!(
        call(&mut a, json!([]))["data"][0],
        json!(["recent", "choice", ["needs", "choice"]])
    );
    assert_eq!(other.tool(&json!({}))["data"], json!(["find"]));
    for _ in 0..64 {
        let q = a.tool(&json!({"call":"price_step","args":[[1,0,1,0]],"remaining":512}));
        assert!(q["fault"].is_null());
    }
    assert_eq!(
        a.tool(&json!({"remaining":4096}))["data"],
        json!(["find", "price_step"])
    );
    assert_eq!(call(&mut a, json!([]))["data"][0][0], "match");
    assert_eq!(
        call(&mut a, json!(["match", "choice"]))["data"][0][0],
        "exact_name"
    );
    assert_eq!(a.tool(&json!({"tokens":0})), Value::Null);
}
