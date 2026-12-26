fn task(a: &mut Agent, args: Value) -> Value {
    a.tool(&json!({"call":"task","args":args,"tokens":4096,"remaining":32768,"take":64}))
}

#[test]
fn task_inputs_are_exact_and_reuse_links_to_the_original_call() {
    let mut a = Agent::open(None).unwrap();
    let run = json!(["run", "choice", [25, 1]]);
    let first = task(&mut a, run.clone());
    assert_eq!(first["data"][0][0], "verified", "{first}");
    let next = task(&mut a, run);
    assert_eq!(first["data"], next["data"]);
    assert_eq!(
        task(&mut a, json!(["recent"]))["data"][0],
        json!([2, "task", 2, 2, [1]])
    );
    assert_eq!(
        task(&mut a, json!(["links", 1]))["data"],
        json!([[2, "uses", 1]])
    );
    let spec = json!([1,1,[["digest",{"1":[0]}]],[{"0":[0]}]]);
    let prior = task(&mut a, json!(["run", spec, [1]]));
    let key = &prior["ref"];
    let args = json!([{"2":[1,0,2]}]);
    let good = json!([[0, [1, 0, 2]]]);
    for bad in [
        json!(["run", key, args]),
        json!(["scoped", key, args, []]),
        json!(["scoped", key, args, [[0, [1, 0]]]]),
        json!(["scoped", key, args, [[0, [1, 0, 3]]]]),
        json!(["scoped", key, [1], good]),
        json!(["scoped", key, args, [[0, [1, 0, 2]], [0, [1, 0, 2]]]]),
        json!(["run",[1,1,[["digest",{"0":[0]}]],[{"0":[0]}]],[0]]),
        json!(["run",[1,1,[["digest",0]],[{"0":[0]}]],[0]]),
        json!(["run",[1,0,[["digest",0],["digest",1]],[{"0":[0]}]],[]]),
        json!(["run",[1,0,[[3,"host"]],[{"0":[0]}]],[]]),
        json!(["run", "choice", [25, 55]]),
    ] {
        let result = task(&mut a, bad.clone());
        assert!(!result["fault"].is_null(), "{bad}: {result}");
    }
    let r = task(&mut a, json!(["scoped", key, args, good]));
    assert_eq!(r["data"], prior["data"], "{r}");
    let recent = task(&mut a, json!(["recent"]));
    assert_eq!(recent["n"], 4);
    assert_eq!(recent["data"][0][4], json!([1, key]));
    let edges = task(&mut a, json!(["edges", r["ref"]]));
    assert!(
        edges["data"]
            .as_array()
            .unwrap()
            .contains(&json!(["ref", 0, 1, 0, [2]]))
    );
    let mut other = Agent::open(None).unwrap();
    assert!(!task(&mut other, json!(["scoped", spec, args, good]))["fault"].is_null());
    for _ in 0..66 {
        assert_eq!(task(&mut a, json!(["run", spec, [1]]))["n"], 1);
    }
    assert_eq!(task(&mut a, json!(["recent"]))["n"], 64);
    assert!(!task(&mut a, json!(["edges", 1]))["fault"].is_null());
}

#[test]
fn agent_tasks_require_every_input_and_replay_the_real_operations() {
    let mut a = Agent::open(None).unwrap();
    let expected = json!([501, 160, "a".repeat(64)]);
    let pack = "a".repeat(64);
    let before = json!([pack,"b".repeat(40),{"x":[1],"y":0}]);
    let after = json!([pack,"c".repeat(40),{"x":[2],"y":0}]);
    let changes = json!([[["x", 0], 1, 2]]);
    let receipts: Value =
        serde_json::from_str(include_str!("../../src/checks/confirmation.json")).unwrap();
    let row = &receipts
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["batch"][2][3] == json!([25]))
        .unwrap()["batch"][4][0];
    let grant = json!([row[2][2], 2, 16, 1, row[4]["metrics"][0]["pair"][0]]);
    let input = hex::encode(include_bytes!("../../fixtures/buyer-open-25.bin"));
    let tickets = json!([[1, 1, 1, "a".repeat(40), [pack, pack], [1]]]);
    let tests = [
        ("buyer", json!([520, grant, input])),
        ("choice", json!([25, 0])),
        ("compare", json!([before, after, changes])),
        ("queue", json!([tickets])),
        (
            "forecast",
            json!([[[expected, 1, 0, 0, 0]], [[expected, 1]]]),
        ),
        ("relative", json!([23, 22])),
        ("action", json!([3])),
        ("ledger", json!([[], [[1]]])),
        ("cost", json!([[[1, 2, 3]], [[1, 3, 2]]])),
        ("receipt", json!([51944901472u64])),
    ];
    for (name, args) in tests {
        let needs = task(&mut a, json!(["needs", name]));
        assert_eq!(
            needs["n"],
            args.as_array().unwrap().len() + 1,
            "{name}: {needs}"
        );
        let value = task(&mut a, json!(["run", name, args]));
        assert!(value["n"].as_u64().unwrap_or(0) > 0, "{name}: {value}");
        if name == "buyer" {
            assert_eq!(value["data"][0][0], 25);
            assert_eq!(value["data"][3][1], json!([3, 2, 3]));
            assert_eq!(
                value["data"].as_array().unwrap().last().unwrap()[0],
                "verified"
            );
        }
    }
    let mut changed = after.clone();
    changed[2]["y"] = json!(1);
    for args in [
        json!([before, changed, changes]),
        json!([before, after, []]),
        json!([before, after, [changes[0], changes[0]]]),
    ] {
        assert!(!task(&mut a, json!(["run", "compare", args]))["fault"].is_null());
    }
}
