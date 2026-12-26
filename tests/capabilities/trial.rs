#[test]
fn trial_entry_and_schema_replay_fit_separate_default_queries() {
    let mut a = fresh();
    for (term, id, key, want) in [
        ("local_trial", 529, "entry", json!({"op":"trial"})),
        ("trial frame", 584, "lf_B", json!([8192, 65536])),
        (
            "trial schema",
            560,
            "record",
            json!(["sh", "ci/record.sh", "run_id", "trial"]),
        ),
    ] {
        let hits = a.tool(&json!({"q":term}));
        assert_eq!(hits["n"], 1, "{hits}");
        let page = a.tool(&hits["data"][0]);
        assert!(page["next"].is_null(), "{page}");
        assert_eq!(page["data"][0][0], id, "{page}");
        assert_eq!(page["data"][1][key], want);
        assert_eq!(page["data"][1]["dispatch"], false);
    }
    assert_eq!(
        all(
            &mut a,
            json!([
                "guard",
                "local_trial",
                "offers",
                "trial_arguments",
                "trial_arguments",
                "checked_by",
                "ci/trial-grid.sh",
                "local_trial",
                "offers",
                "trial_frames",
                "trial_frames",
                "checked_by",
                "examples/trial-frames.rs"
            ])
        ),
        vec![json!([1, 4])]
    );
}

#[test]
fn current_trial_limits_require_the_live_tag_and_final_wire_length() {
    let mut agent = fresh();
    let frames = all(&mut agent, json!(["show", "trial_frames"]));
    let live = all(&mut agent, json!(["show", frames[1]["live"]]));
    assert_eq!(live[0][1], "trial_live");
    assert_eq!(
        live[1]["from"],
        json!(["tools/list", "zyme_trial", "_meta", Agent::TRIAL_FRAME_KEY])
    );
    let tag = json!(Agent::trial_frames());
    assert_eq!(tag, json!([1, frames[1]["lf_B"][0], frames[1]["lf_B"][1]]));
    let check = |value: Value, bytes: u64, status: &str| {
        let mut recipe = live[1]["task"].clone();
        recipe[2] = json!([value, bytes]);
        let reply = fresh().request(&json!([63, recipe])).unwrap();
        assert_eq!(
            reply[1]["data"],
            json!([{"status":status,"hold":status!="fits","dispatch":false,"retry":false}])
        );
    };
    for (n, verdict) in [
        (0, "unknown"),
        (4096, "fits"),
        (8192, "fits"),
        (8193, "reject"),
        (65536, "reject"),
        (65537, "close"),
    ] {
        check(tag.clone(), n, verdict);
    }
    for value in [
        Value::Null,
        json!([]),
        json!({"version":"0.5.0"}),
        json!([2, 8192, 65536]),
        json!([1, 4096, 65536]),
        json!([1, 8192, 65536, 0]),
        json!([1, 8192.0, 65536]),
    ] {
        check(value, 4096, "unknown");
    }
}

#[test]
fn install_search_resolves_one_pinned_example_without_approving_a_build() {
    let mut agent = fresh();
    let spec: Value =
        serde_json::from_str(include_str!("../../src/agent/context/tasks/catalog.json")).unwrap();
    let install = &spec["install"];
    let mut call = Value::Null;
    for search in [
        "trial install",
        "install trial",
        "wtn-zyme-trial",
        "cargo install",
    ] {
        let found = agent.tool(&json!({"q":search,"remaining":4096}));
        assert_eq!(found["n"], 1, "{found}");
        let page = agent.tool(&found["data"][0]);
        assert!(page["next"].is_null(), "{page}");
        assert_eq!(page["data"][0][0], 566);
        let rule = &page["data"][1];
        assert_eq!(rule["target"], 529);
        assert_eq!(
            rule["source"],
            "src/agent/context/tasks/catalog.json#/install"
        );
        assert_eq!(rule["build_rev"], install["argv"][5]);
        assert_eq!(rule["origin"], 586);
        assert_eq!(rule["dispatch"], false);
        assert_eq!(rule["publish"], false);
        assert_eq!(rule["tool"], "zyme_trial");
        call = rule["check"].clone();
    }
    assert_eq!(
        all(
            &mut agent,
            json!([
                "guard",
                "local_trial",
                "offers",
                "trial_install",
                "trial_install",
                "requires",
                "host_authority"
            ])
        ),
        vec![json!([1, 2])]
    );
    let pin = install["argv"][5].as_str().unwrap();
    let proof: Value = serde_json::from_str(include_str!("../../ci/trial-pin.json")).unwrap();
    let origin = agent.tool(&json!({"call":"find","args":["show",586],"remaining":4096}));
    assert!(origin["next"].is_null(), "{origin}");
    let spec = &origin["data"][1];
    assert_eq!(spec["dispatch"], false);
    assert_eq!(spec["publish"], false);
    assert_eq!(spec["frames"], 584);
    assert_eq!(
        spec["verify"],
        json!(["sh", "ci/trial-pin.sh", proof["source"][1], pin])
    );
    assert_eq!(spec["receipt"], "ci/trial-pin.json");
    assert!(pin.len() == 40 && pin.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!(
        install["argv"],
        json!([
            "cargo",
            "install",
            "--git",
            "https://github.com/kimjooyoon/wtn-zyme",
            "--rev",
            pin,
            "--locked",
            "--example",
            "wtn-zyme-trial",
            "--root",
            ".",
            env!("CARGO_PKG_NAME")
        ])
    );
    assert_eq!(install["auto_run"], false);
    assert_eq!(install["review_source"], true);
    assert_eq!(install["network"], "build only");
    assert_eq!(call, json!([63, ["run", "verify_install", ["$install"]]]));
    let verify = |candidate: &Value| {
        let mut frame = call.clone();
        frame[1][2][0] = candidate.clone();
        fresh().request(&frame).unwrap()[1].clone()
    };
    let ok = verify(install);
    assert_eq!(ok["data"][0]["sha256"], proof["descriptor"]);
    assert_eq!(ok["data"][0]["launch"], json!(["./bin/wtn-zyme-trial"]));
    assert_eq!(ok["data"][0]["tool"], "zyme_trial");
    assert_eq!(ok["data"][0]["scope"], "descriptor_only");
    assert_eq!(ok["data"][0]["dispatch"], false);
    assert_eq!(ok["data"][0]["publish"], false);
    let deny = |v: &Value| {
        let result = verify(v);
        assert_eq!(result["fault"], "integrity", "{result}");
        assert!(result["data"].is_null());
    };
    deny(&Value::Null);
    for key in install.as_object().unwrap().keys() {
        let mut v = install.clone();
        v.as_object_mut().unwrap().remove(key);
        deny(&v);
    }
    for (i, _) in install["argv"].as_array().unwrap().iter().enumerate() {
        let mut v = install.clone();
        v["argv"].as_array_mut().unwrap().remove(i);
        deny(&v);
    }
    for (i, value) in [
        (3, "https://invalid.example"),
        (5, "main"),
        (8, "wtn-zyme"),
        (10, ".."),
        (11, "deals"),
    ] {
        let mut v = install.clone();
        v["argv"][i] = json!(value);
        deny(&v);
    }
    let mut v = install.clone();
    v["argv"].as_array_mut().unwrap().push(json!("--force"));
    deny(&v);
    for (key, value) in [
        ("launch", json!(["./bin/wtn-zyme"])),
        ("auto_run", json!(true)),
        ("review_source", json!(false)),
        ("publish", json!(true)),
        ("network", json!(true)),
        ("cwd", json!(".")),
    ] {
        let mut v = install.clone();
        v[key] = value;
        deny(&v);
    }
}
