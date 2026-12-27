use super::*;

fn call(a: &mut Agent, args: Value) -> Value {
    a.tool(&json!({"call":"task","args":args,"remaining":16384,"take":64}))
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
