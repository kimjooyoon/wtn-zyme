#[test]
fn reviewed_receipt_can_feed_another_read_and_a_separate_quote() {
    let mut a = fresh();
    let plan = all(&mut a, json!(["show", "phase_refresh"]));
    let info = all(&mut a, json!(["show", plan[1]["costs"]]));
    let bind = all(&mut a, json!(["show", plan[1]["route"]]));
    let from = all(&mut a, json!(["show", plan[1]["source"]]));
    assert_eq!(bind[1]["receipt"], plan[2]["query"]);
    assert_eq!(info[1]["probe"], json!([13, 105]));
    let q = &from[2]["example"];
    let task = |a: &mut Agent, args: Value| {
        a.tool(&json!({"call":"task","args":args,"tokens":1024,"remaining":8192}))
    };
    let saved = task(
        &mut a,
        json!(["run", from[2]["task"], &q.as_array().unwrap()[2..]]),
    );
    let path = json!([saved["ref"], 0, 4]);
    let origin = &saved["data"][0][4];
    let host = all(&mut a, json!(["show", "commit_window_program"]));
    let mut quote = host[2]["example"].clone();
    quote[6] = json!([[9, 2], [3, 1]]);
    quote[7] = json!(0);
    let inputs = json!([{"2":path},quote[2],8192]);
    let name = &plan[2]["task"];
    for bad in [
        json!(["run", name, inputs]),
        json!(["scoped", name, inputs, [[0, [saved["ref"], 0]]]]),
        json!(["scoped", name, inputs, [[0, [saved["ref"], 0, 3]]]]),
    ] {
        assert_eq!(task(&mut a, bad)["fault"], "reference");
    }
    let reply = task(&mut a, json!(["scoped", name, inputs, [[0, path]]]));
    let expected = a
        .request(&json!([64, 130, quote[2], quote[6], 8192]))
        .unwrap();
    assert_eq!(reply["data"], json!([expected]), "{reply}");
    assert_eq!(expected[6], false);
    assert_ne!(expected[4], origin[4]);
    assert_eq!(
        a.request(&json!([64, 139, origin, quote[2], 8192]))
            .unwrap(),
        expected
    );
    let bound = json!([reply["ref"], 0]);
    let args = json!([{"2":bound},[],quote[2],quote[3],quote[4],quote[5]]);
    let proposal = task(
        &mut a,
        json!(["scoped", "phase_quote_patch", args, [[0, bound]]]),
    );
    assert_eq!(
        proposal["data"],
        json!([a.request(&quote).unwrap()]),
        "{proposal}"
    );
    assert!(proposal["data"][0][3].is_null());
    assert_eq!(proposal["data"][0][4], false);
}

#[test]
fn renewal_and_cost_lookup_fit_the_first_default_page() {
    let mut a = fresh();
    for key in ["phase_refresh", "phase_refresh_costs"] {
        let v = a.tool(&json!({"call":"find","args":["show",key],"remaining":8192}));
        assert_eq!(v["data"][0][1], key, "{v}");
        assert_eq!(v["data"].as_array().unwrap().len(), 3, "{v}");
        assert!(v["next"].is_null());
        assert!(v["left"].as_u64().unwrap() >= 8192 - 384);
        if key == "phase_refresh" {
            assert_eq!(v["data"][2]["task"], key);
            assert_eq!(v["data"][2]["query"][1][1], json!(["ref", "row", 4]));
            assert_eq!(v["data"][2]["dispatch"], false);
        } else {
            assert_eq!(v["data"][1]["pairs"][1][1], "phase_refresh");
            assert_eq!(v["data"][2]["units"], json!(["ns", "heap_B"]));
        }
    }
}
