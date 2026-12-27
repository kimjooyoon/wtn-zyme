use super::{Agent, Value, json};

fn request(a: &mut Agent, call: &str, args: Value) -> Value {
    a.tool(&json!({"call":call,"args":args,"remaining":16384,"tokens":4096,"take":64}))
}

fn rows(a: &mut Agent, call: &str, args: Value) -> Value {
    let result = request(a, call, args);
    assert!(
        result["fault"].is_null() && result["next"].is_null(),
        "{result}"
    );
    assert_eq!(result["n"], result["data"].as_array().unwrap().len());
    result["data"].clone()
}

fn review_only(a: &mut Agent, plan: &Value, candidates: &[&str]) -> Value {
    let tasks: Vec<_> = candidates
        .iter()
        .map(|name| json!(["similar_shape", name, ["needs", name]]))
        .collect();
    let links: Vec<_> = candidates
        .iter()
        .map(|name| json!([1395,"similar_shape",name,{"call":"task","args":["needs",name]}]))
        .collect();
    assert_eq!(rows(a, "task", json!(["match", plan])), json!(tasks));
    assert_eq!(rows(a, "find", json!([9, plan])), json!(links));
    let needs = rows(a, "task", json!(["needs", plan]));
    let arity = plan[1].as_u64().unwrap() as usize;
    let ports = needs.as_array().unwrap();
    assert_eq!(&ports[1 + arity..], tasks.as_slice());
    for (i, port) in ports[1..=arity].iter().enumerate() {
        assert_eq!(port[0], "require");
        assert_eq!(port[1], i);
        assert!(port[2].is_null());
    }
    needs
}

#[test]
fn input_permutation_keeps_the_custom_bindings_at_lookup_and_execution() {
    let mut a = Agent::open(None).unwrap();
    let mut plan = rows(&mut a, "task", json!(["show", "quote_order"]))[0].clone();
    assert_eq!(
        rows(&mut a, "find", json!([9, plan])),
        json!([[1395,"exact_plan","quote_order",{"call":"task","args":["needs","quote_order"]}]])
    );
    plan[2][0].as_array_mut().unwrap().swap(2, 3);
    let needs = review_only(
        &mut a,
        &plan,
        &["quote_order", "quote_series", "quote_slots"],
    );
    assert_eq!(needs[1][3], json!([[0, 2, []]]));
    assert_eq!(needs[2][3], json!([[0, 1, []]]));
    let snapshot = "ab".repeat(32);
    let names = json!(["m1", "m2", "m1", "m3", "m2"]);
    let rejected = request(&mut a, "task", json!(["run", plan, [snapshot, names]]));
    assert_eq!(rejected["fault"], "shape");
    assert_eq!(rows(&mut a, "task", json!(["recent"])), json!([]));
    let run = request(&mut a, "task", json!(["run", plan, [names, snapshot]]));
    assert_eq!(run["data"], json!([0, 1, 0, 2, 1]));
    assert_eq!(
        rows(&mut a, "task", json!(["show", run["ref"]])),
        json!([plan])
    );
    assert_eq!(
        rows(&mut a, "task", json!([])),
        json!([["match", "name|terms|plan"]])
    );
    assert_eq!(
        rows(&mut a, "task", json!(["recent"])),
        json!([[run["ref"], "task", 1, 0, []]])
    );
}

#[test]
fn changing_a_dependency_without_changing_input_ports_stays_ambiguous() {
    let mut a = Agent::open(None).unwrap();
    for name in ["checked_program", "claim_commit"] {
        let mut plan = rows(&mut a, "task", json!(["show", name]))[0].clone();
        let original = rows(&mut a, "task", json!(["needs", plan]));
        assert_eq!(original[6], json!(["exact_plan", name, ["needs", name]]));
        assert_eq!(plan[2][4][1], json!({"0":[3,1]}));
        plan[2][4][1] = json!({"0":[0,2]});
        let revised = review_only(&mut a, &plan, &["checked_program", "claim_commit"]);
        assert_ne!(original[0][1], revised[0][1]);
        for index in 1..=5 {
            assert_eq!(original[index][3], revised[index][3]);
        }
        let page = a.tool(&json!({"call":"find","args":["match",plan],"take":1,"remaining":4096}));
        assert_eq!(page["n"], 2);
        assert_eq!(page["data"][0][2], "checked_program");
        let more = a.tool(&page["next"]);
        assert_eq!(more["ref"], page["ref"]);
        assert_eq!(
            more["data"],
            json!([[1395,"similar_shape","claim_commit",{"call":"task","args":["needs","claim_commit"]}]])
        );
        assert_eq!(
            a.tool(&more["data"][0][3])["data"][0][1],
            rows(&mut a, "task", json!(["needs", "claim_commit"]))[0][1]
        );
    }
    assert_eq!(rows(&mut a, "task", json!(["recent"])), json!([]));
}

#[test]
fn matching_terms_and_foreign_qualifiers_never_satisfy_a_guard() {
    let mut a = Agent::open(None).unwrap();
    let order = "wtn-zyme#quote_order";
    let slots = "wtn-zyme#quote_slots";
    assert_eq!(
        rows(
            &mut a,
            "find",
            json!(["guard", "wtn-zyme#name", "available"])
        ),
        json!([[1, 1]])
    );
    assert_eq!(
        rows(
            &mut a,
            "find",
            json!([8, [order, "available"], [order, "requires", slots]])
        ),
        json!([[1, 2]])
    );
    for key in ["foreign#name", "foreign#quote_order", "quote#order"] {
        let rejected = request(&mut a, "find", json!([9, key]));
        assert_eq!(rejected["fault"], "shape", "{key}");
        assert_eq!(rejected["at"], 1);
        assert!(rejected.get("data").is_none());
        assert_eq!(
            request(&mut a, "task", json!(["match", key]))["fault"],
            "shape"
        );
        assert_eq!(
            rows(&mut a, "find", json!([format!("?{key}")])),
            json!([[0, "unknown"]])
        );
        assert_eq!(
            rows(&mut a, "find", json!(["guard", key, "available"])),
            json!([[0, 0, "unknown", 0]])
        );
    }
    for (term, name) in [
        ("order quote", "quote_order"),
        ("slots quote", "quote_slots"),
    ] {
        let hit = rows(&mut a, "find", json!([9, term]));
        assert!(
            hit.as_array()
                .unwrap()
                .contains(&json!([1395,"terms",name,{"call":"task","args":["needs",name]}]))
        );
        assert_eq!(
            rows(
                &mut a,
                "find",
                json!([8, [order, "available"], [term, "available"]])
            ),
            json!([[0, 1, "unknown", 0]])
        );
    }
    for target in ["slots quote", "foreign#quote_slots"] {
        assert_eq!(
            rows(&mut a, "find", json!([8, [order, "requires", target]])),
            json!([[0, 0, "unknown", 2]])
        );
    }
    assert_eq!(rows(&mut a, "task", json!(["recent"])), json!([]));
}
