#[test]
fn phase_ingest_compiles_snapshot_without_host_authority_and_reuses_only_verified_bytes() {
    let mut a = fresh();
    let plan = all(&mut a, json!(["show", "phase_ingest"]));
    let host = all(&mut a, json!(["show", plan[1]["host"]]));
    let costs = all(&mut a, json!(["show", plan[1]["costs"]]));
    let abi: Value = serde_json::from_str(include_str!("../../../bridge/protocol.json")).unwrap();
    for (k, rows) in [("compile", &plan), ("host", &host), ("costs", &costs)] {
        assert_eq!(abi["matched"]["phase_ingest"][k], json!(&rows[1..3]));
    }
    assert_eq!(
        abi["argv"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v[0] == 138)
            .collect::<Vec<_>>(),
        [&host[1]["argv"]]
    );
    assert_eq!(host[0][2], "needs_bridge");
    assert_eq!(host[1]["read_only"], true);
    assert_eq!(host[1]["dispatch"], false);
    assert_eq!(costs[2]["same_stdin"], true);
    let q = &plan[2]["example"];
    let receipt = a.request(q).unwrap();
    let frame = a
        .request(&json!([64, 130, q[2], [[9, 2], [3, 1]], q[4]]))
        .unwrap();
    assert_eq!(receipt[4], frame);
    assert_eq!(receipt[2], json!([36, 2, 3]));
    assert_eq!(receipt[5], false);
    let run = |a: &mut Agent, args: Value| {
        a.tool(&json!({"call":"task","args":args,"tokens":1024,"remaining":8192}))
    };
    let first = run(
        &mut a,
        json!(["run", plan[2]["task"], [q[2], q[3], q[4], q[5]]]),
    );
    assert_eq!(first["data"], json!([receipt]), "{first}");
    let compact = a.request(&json!([64, 133, frame, 128])).unwrap();
    let inferred = run(
        &mut a,
        json!(["run", plan[2]["min"][0], [q[2], q[3], q[4], 128]]),
    );
    assert_eq!(
        inferred["data"],
        json!([receipt[2], receipt[3], compact]),
        "{inferred}"
    );
    let parent = json!([first["ref"], 0, 4]);
    let pin = "c1".repeat(32);
    let args = json!([{"2":parent},pin,1024]);
    let via = run(
        &mut a,
        json!(["scoped", "phase_read_min", args, [[0, parent]]]),
    );
    assert_eq!(
        via["data"][1],
        a.request(&json!([64, 130, pin, [[9, 2], [3, 1]], 1024]))
            .unwrap(),
        "{via}"
    );
    assert_eq!(
        run(&mut a, json!(["run", "phase_read_min", args]))["fault"],
        "reference"
    );
    let mut small = q.clone();
    small[5] = json!(0);
    let reduced = a.request(&small).unwrap();
    assert_eq!(reduced[3], receipt[3]);
    assert!(reduced[4][5].is_null());
    assert!(a.request(&json!([64, 133, reduced[4], 128])).is_err());
}
