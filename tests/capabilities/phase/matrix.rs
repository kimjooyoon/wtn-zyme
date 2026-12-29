include!("matrix/commit.rs");
#[test]
fn matrix_paths_preserve_scope_and_approval_across_tasks() {
    let mut a = fresh();
    let plan = all(&mut a, json!(["show", "phase_matrix"]));
    let host = all(&mut a, json!(["show", plan[1]["host"]]));
    let costs = all(&mut a, json!(["show", plan[1]["costs"]]));
    let protocol: Value =
        serde_json::from_str(include_str!("../../../bridge/protocol.json")).unwrap();
    let contract = &protocol["matched"]["phase_matrix"];
    for (name, rows) in [("compile", &plan), ("host", &host), ("costs", &costs)] {
        assert_eq!(contract[name], json!(&rows[1..3]));
    }
    assert_eq!(host[1]["scope"], "entire_base");
    assert_eq!(costs[1]["probe"], json!([13, 106]));
    let found = all(&mut a, json!(["search", "phase_matrix"]));
    assert!(found.iter().any(|v| v[0] == 1850), "{found:?}");
    let sample = &plan[2];
    let q = &sample["example"];
    let raw = a.request(q).unwrap();
    assert_eq!(raw[1], 135);
    assert_eq!(raw[2][0], 3);
    assert_eq!(raw[2][1], json!([0, 5]));
    assert_eq!(raw[2][2][1], 30);
    assert_eq!(raw[3], 64);
    assert_eq!(raw[6], false);
    for (task, args) in [
        (&sample["task"], json!([q[2], q[3], q[4], q[5], q[6]])),
        (&sample["mcp"], json!([q[2], sample["args"], q[5], q[6]])),
    ] {
        let saved =
            a.tool(&json!({"call":"task","args":["run",task,args],"tokens":512,"remaining":4096}));
        assert_eq!(saved["data"], json!([raw]), "{saved}");
    }
    let mut bounded = q.clone();
    for cap in [0, 127, 128] {
        bounded[6] = json!(cap);
        let result = a.request(&bounded).unwrap();
        assert_eq!(result[4], raw[4]);
        assert_eq!(result[5].is_null(), cap < 128);
    }
    let mut other = q.clone();
    other[3][2] = json!(5);
    assert_ne!(a.request(&other).unwrap()[4], raw[4]);
}
