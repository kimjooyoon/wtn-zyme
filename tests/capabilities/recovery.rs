#[test]
fn recover_reward_has_no_write_or_attribution_edge() {
    let mut a = fresh();
    let page = a.tool(&json!({"call":"find","args":["show","recover_reward"],"remaining":4096}));
    assert!(page["next"].is_null(), "{page}");
    assert_eq!(page["data"][0][0], 569);
    let entry = &page["data"][1];
    assert_eq!(entry["task"][1], "recover_reward");
    assert!(entry["attribution"].is_null());
    assert_eq!(entry["dispatch"], false);
    assert_eq!(entry["retry"], false);
    let scope: Value = serde_json::from_str(include_str!("../../proof/ledger/scope.json")).unwrap();
    let spec = &scope["kernel"]["transfer"];
    for (i, key) in spec["terms"].as_array().unwrap().iter().enumerate() {
        assert_eq!(entry["terms"][4 + 2 * i], 1 << i);
        assert_eq!(&entry["terms"][5 + 2 * i], key);
    }
    for p in spec["proofs"].as_array().unwrap() {
        assert!(
            include_str!("../../proof/ledger/Check.lean")
                .contains(&format!("``{},", p.as_str().unwrap()))
        );
    }
    assert_eq!(
        all(
            &mut a,
            json!([
                "guard",
                "task_graph",
                "uses",
                "recover_reward",
                "recover_reward",
                "checked_by",
                "proof/ledger/Transfer.lean",
                "recover_reward",
                "excludes",
                "retry_uncertain_write"
            ])
        ),
        vec![json!([1, 3])]
    );
}

#[test]
fn recover_intake_binds_the_complete_stored_read_and_holds_other_receipts() {
    let mut agent = fresh();
    let hits = all(&mut agent, json!(["search", "intake custody"]));
    assert_eq!(hits[0][1], "recover_intake");
    let entry = &all(&mut agent, json!(["show", hits[0][0]]))[1];
    let scope: Value = serde_json::from_str(include_str!("../../proof/ledger/scope.json")).unwrap();
    let spec = &scope["kernel"]["intake"];
    assert_eq!(entry["task"][1], spec["task"][1]);
    assert_eq!(entry["read"][1], "check");
    assert_eq!(entry["dispatch"], false);
    assert_eq!(entry["retry"], false);
    for name in spec["proofs"].as_array().unwrap() {
        assert!(
            include_str!("../../proof/ledger/Check.lean")
                .contains(&format!("``{},", name.as_str().unwrap()))
        );
    }
    assert_eq!(
        all(
            &mut agent,
            json!([
                "guard",
                "task_graph",
                "uses",
                "recover_intake",
                "recover_intake",
                "checked_by",
                "proof/ledger/Intake.lean",
                "recover_intake",
                "excludes",
                "retry_uncertain_write"
            ])
        ),
        vec![json!([1, 3])]
    );
    let invoke = |bound: bool, files: &Value, observed: &Value, next: Value| {
        let mut recipe = entry["task"].clone();
        recipe[2] = json!([bound, files, observed]);
        let result = fresh().request(&json!([63, recipe])).unwrap();
        let positions = |key: &str| {
            next.as_array()
                .unwrap()
                .iter()
                .enumerate()
                .filter_map(|(i, v)| (v == key).then_some(i))
                .collect::<Vec<_>>()
        };
        assert!(result[1]["next"].is_null());
        assert!(serde_json::to_vec(&result).unwrap().len() <= 384);
        assert_eq!(
            result[1]["data"],
            json!([{"stop":positions("stop"),"hold":positions("hold"),"review":positions("review"),"adoption":null,"retry":false,"dispatch":false}])
        );
    };
    let single = &spec["sample"][0];
    let file = json!([single[0]["file"]]);
    invoke(true, &file, single, json!(["stop"]));
    let mut unknown = single.clone();
    unknown[0]["collision"]["bytes"] = "unknown".into();
    unknown[0]["next"] = "hold".into();
    unknown[1]["intake"]["stored_bytes"] = 0.into();
    invoke(true, &file, &unknown, json!(["hold"]));
    for (path, replacement) in [
        ("/0/collision/v", json!(2)),
        ("/0/collision/bytes", json!("different")),
        ("/0/refused", json!("other_kit")),
        ("/0/next", json!("retry")),
        ("/0/collision/source", json!("batch")),
        ("/1/intake/created", json!(1)),
        ("/1/intake/stored_bytes", json!(1)),
        ("/1/intake/route_bytes", json!(1)),
        ("/1/intake/judged", json!(0)),
        ("/1/intake/v", Value::Null),
        ("/1/refused", json!(0)),
    ] {
        let mut bad = single.clone();
        *bad.pointer_mut(path).unwrap() = replacement;
        invoke(true, &file, &bad, json!(["hold"]));
    }
    let batch = &spec["sample"][1];
    let ids = json!([batch[0]["file"], batch[1]["file"], batch[2]["file"]]);
    let hold = json!(["hold", "hold", "hold"]);
    invoke(true, &ids, batch, json!(["stop", "review", "stop"]));
    invoke(false, &ids, batch, hold.clone());
    let mut changed = batch.clone();
    changed.as_array_mut().unwrap().swap(0, 1);
    invoke(true, &ids, &changed, hold.clone());
    let mut changed = batch.clone();
    changed[0]["kept"] = "foreign".into();
    invoke(true, &ids, &changed, hold.clone());
    let mut changed = batch.clone();
    changed.as_array_mut().unwrap().remove(1);
    invoke(true, &ids, &changed, hold.clone());
    invoke(true, &ids, &Value::Null, hold);
    let mut copies = vec![single[0].clone(); 64];
    let mut keys = vec![];
    for (i, row) in copies.iter_mut().enumerate() {
        row["file"] = json!(format!("k{i}"));
        keys.push(row["file"].clone());
    }
    let size = single[1]["intake"]["input_bytes"].as_u64().unwrap();
    copies.push(json!({"files":64,"refused":64,"intake":{
        "v":1,"judged":64,"created":0,"runs":1,"input_bytes":64*size,"stored_bytes":size,"route_bytes":65536}}));
    invoke(true, &json!(keys), &json!(copies), json!(vec!["stop"; 64]));
    copies[64]["intake"]["stored_bytes"] = json!(size + 1);
    invoke(true, &json!(keys), &json!(copies), json!(vec!["hold"; 64]));
    for n in [0, 65] {
        let keys = vec!["x"; n];
        let rejected = fresh()
            .request(&json!([63, ["run", "recover_intake", [true, keys, []]]]))
            .unwrap();
        assert_eq!(rejected[1]["fault"], "limit");
        assert!(rejected[1].get("data").is_none());
    }
}

#[test]
fn recovery_calls_and_cost_lookups_fit_the_default_page() {
    let mut a = fresh();
    for key in [
        "resume_read",
        "recover_reward",
        "recover_intake",
        "intake_observations",
    ] {
        let args = json!(["show", key]);
        let page = a.tool(&json!({"call":"find","remaining":8192,"args":args}));
        assert!(page["next"].is_null(), "{page}");
        assert_eq!(page["data"][0][1], key);
        let authority = if key == "resume_read" {
            "host"
        } else {
            "dispatch"
        };
        assert_eq!(page["data"][1][authority], false);
        assert_eq!(page["data"], json!(all(&mut a, args)));
        assert!(8192 - page["left"].as_u64().unwrap() <= 384);
        if key == "intake_observations" {
            assert_eq!(page["data"][1]["peer"], "wtn/reorder_start");
        }
    }
}

#[test]
fn intake_observations_bind_equal_outputs_to_their_own_costs() {
    let scope: Value = serde_json::from_str(include_str!("../../proof/ledger/scope.json")).unwrap();
    let spec = &scope["kernel"]["intake"];
    let obs = &spec["observations"];
    let mut a = fresh();
    let graph = all(&mut a, json!(["show", "recover_intake"]));
    let node = all(&mut a, json!(["show", graph[1]["observations"]]));
    let view = &node[1]["view"];
    assert_eq!(
        scope.pointer(view[3].as_str().unwrap()),
        Some(&obs["rows"][5]["ns_rss_B"])
    );
    assert_eq!(obs["source"][1], spec["peer"][1]);
    assert!(obs["claim"].is_null());
    let rows = obs["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 6);
    for (i, row) in rows.iter().enumerate() {
        let n = [1, 4, 32][i / 2];
        assert_eq!(row["op"], ["check", "accept"][i % 2]);
        assert_eq!(row["n"], n);
        assert_eq!(row["equal"], true);
        for key in ["judged", "runs"] {
            assert_eq!(row["meter"][key], n);
        }
        assert_eq!(row["meter"]["created"], if i % 2 == 0 { 0 } else { n });
        assert_eq!(
            row["meter"]["route_bytes"],
            if n == 1 { 0 } else { n * 1024 }
        );
        for side in 0..2 {
            for cost in 0..2 {
                let mut values = row["raw"][side]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|pair| pair[cost].as_u64().unwrap())
                    .collect::<Vec<_>>();
                assert_eq!(values.len(), 5);
                values.sort_unstable();
                assert_eq!(row["ns_rss_B"][side][cost], values[2]);
            }
        }
    }
}
