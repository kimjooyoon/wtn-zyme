#[test]
fn commit_matrix_examples_prepare_without_dispatch_and_save_only_verified_read() {
    let mut a = fresh();
    let plan = all(&mut a, json!(["show", "commit_matrix"]));
    let prep = all(&mut a, json!(["show", plan[1]["preflight"]]));
    let host = all(&mut a, json!(["show", plan[1]["host"]]));
    let costs = all(&mut a, json!(["show", plan[1]["costs"]]));
    let protocol: Value =
        serde_json::from_str(include_str!("../../../../bridge/protocol.json")).unwrap();
    let schema = &protocol["matched"]["event_matrix"];
    for (k, rows) in [
        ("compile", &plan),
        ("prepare", &prep),
        ("host", &host),
        ("costs", &costs),
    ] {
        assert_eq!(schema[k], json!(&rows[1..3]))
    }
    let argv = protocol["argv"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v[0] == 136)
        .collect::<Vec<_>>();
    assert_eq!(argv, [&host[1]["argv"]]);
    assert_eq!(
        protocol["matched"]["event_recovery"]["matrix"],
        plan[2]["ticket"]
    );
    assert_eq!(
        protocol["matched"]["event_resume"]["limits"]["matrix"][0],
        136
    );
    assert_eq!(costs[1]["probe"], json!([13, 107]));
    assert_eq!(host[2]["uncertain"], 21);
    let sample = &prep[2]["example"];
    let q = &plan[2]["example"];
    assert_eq!(
        sample.as_array().unwrap()[2..7],
        q.as_array().unwrap()[2..7]
    );
    let quote = a.request(q).unwrap();
    let ready = a.request(sample).unwrap();
    assert_eq!(ready[2], quote);
    assert!(quote[3].is_null());
    assert_eq!(ready[4], false);
    assert_eq!(ready[3][1], 129);
    assert_eq!(ready[3][2][1], 117);
    assert_eq!(ready[3][3][1], 120);
    assert_eq!(ready[3][4], 36);
    assert_eq!(ready[3][5], false);
    assert_eq!(ready[3][3][4].as_str().unwrap().len(), 82);
    let call = |a: &mut Agent, args: Value| {
        a.tool(&json!({"call":"task","args":args,"tokens":1024,"remaining":8192}))
    };
    let v = call(
        &mut a,
        json!(["run", plan[1]["task"], [q[2], q[3], q[4], q[5], q[6]]]),
    );
    assert_eq!(v["data"], json!([quote]));
    let prior = call(
        &mut a,
        json!(["run", "phase_matrix", [q[2], q[6][0], q[6][1], 1152, 128]]),
    );
    let parent = json!([prior["ref"], 0]);
    let arg = json!([q[2],q[3],q[4],q[5],{"2":parent},sample[7],sample[8],82]);
    let used = call(
        &mut a,
        json!(["scoped", prep[1]["task"], arg, [[4, parent]]]),
    );
    assert_eq!(used["data"], json!([ready]), "{used}");
    assert_eq!(
        call(&mut a, json!(["run", prep[1]["task"], arg]))["fault"],
        "reference"
    );
    let mut direct = sample.clone();
    direct[6] = json!({"ids":{"prefix":"c","first":"1","step":2,"count":5},"repeat":3,"windows":[[1,3],[3,1,2],[1,3]]});
    assert_eq!(a.request(&direct).unwrap(), ready);
    direct[6]["revision"] = q[2].clone();
    assert!(a.request(&direct).is_err());
    let mut changed = sample.clone();
    changed[6][1][2] = json!([1, 2]);
    let other = a.request(&changed).unwrap();
    assert_ne!(ready[2][1][3], other[2][1][3]);
    assert_ne!(ready[3][2][2], other[3][2][2]);
    assert_eq!(ready[3][2][3][2][0][4], other[3][2][3][2][0][4]);
}

#[test]
fn matrix_prepare_refuses_missing_recovery_bytes_or_changed_135_result() {
    let mut a = fresh();
    let sample = all(&mut a, json!(["show", "matrix_prepare"]))[2]["example"].clone();
    let q = &sample;
    let mut old = sample.clone();
    old[6] = a
        .request(&json!([64, 135, q[2], q[6][0], q[6][1], 1152, 128]))
        .unwrap();
    assert_eq!(a.request(&old).unwrap(), a.request(&sample).unwrap());
    for (ptr, bad) in [
        ("/7", json!(1 << 27)),
        ("/8", json!("00".repeat(32))),
        ("/3", json!("01".repeat(32))),
        ("/2", json!("03".repeat(32))),
        ("/6/0", json!(63)),
        ("/6/1", json!(126)),
        ("/6/2/2/0", json!(0)),
        ("/6/3", json!(65)),
        ("/6/4", json!("00".repeat(32))),
        ("/6/5", Value::Null),
        ("/6/6", json!(true)),
        ("/7", json!(-1)),
        ("/9", json!(81)),
    ] {
        let mut bad_q = old.clone();
        *bad_q.pointer_mut(ptr).unwrap() = bad;
        assert!(a.request(&bad_q).is_err(), "{ptr}");
    }
    old[6] = a
        .request(&json!([64, 135, q[2], q[6][0], q[6][1], 1151, 128]))
        .unwrap();
    assert!(a.request(&old).is_err());
    let mut stale = sample.clone();
    stale[6] = json!([[0, 1, 32768, 1], [[0, 32768, 1, 0, 256]]]);
    stale[9] = json!(3118);
    let ok = a.request(&stale).unwrap();
    assert_eq!(ok[3][4], 8421376);
    assert_eq!(ok[3][3][4].as_str().unwrap().len(), 3118);
    stale[9] = json!(3117);
    assert!(a.request(&stale).is_err());
}
