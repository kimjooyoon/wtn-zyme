#[test]
fn build_discovery_and_reuse_are_read_only() {
    let mut agent = Agent::open(None).unwrap();
    for (key, id) in [("claim_build", 1656), ("verified_snapshot", 1657), ("mcp_release", 2296)] {
        let v = agent
            .request(
                &json!([52,{"call":"find","args":["show",key],"remaining":16384,"tokens":512}]),
            )
            .unwrap();
        let rows = &v[1]["data"];
        assert_eq!(rows[0][0], id);
        assert_eq!(rows[0][1], key);
        assert_eq!(rows[1]["dispatch"], false);
        if key == "mcp_release" {
            assert_eq!(rows[1]["argv"], json!([17,87]));
            assert_eq!(rows[2]["unsigned_mcp"], false);
        }
    }
    let d = |s: &str| s.repeat(64);
    let scope = json!(["a".repeat(40), 20, 1, "arm64_linux", d("1")]);
    let producer = json!([scope, 2, 0, [d("b"), d("c"), d("d")], 0, 80, 66, d("a")]);
    let observed = json!([scope, 3601, 1, [d("b"), d("5"), d("6")], 1, 78, 73, d("8")]);
    let mut run = |v: &Value| agent.request(&json!([55, 9, producer, v]));
    let at = run(&json!([scope, 2])).unwrap();
    assert_eq!(at[3], 0);
    assert_eq!(at[4], false);
    assert_eq!(at[5], false);
    let hit = run(&observed).unwrap();
    assert_ne!(at[2], hit[2]);
    assert_eq!(hit[4], true);
    assert_eq!(hit[5], true);
    assert_eq!(hit[6], false);
    for (ptr, v, code) in [
        ("/0/0", json!("2".repeat(40)), 1),
        ("/0/1", json!(21), 1),
        ("/0/2", json!(2), 1),
        ("/0/3", json!("arm64_apple"), 1),
        ("/0/4", json!(d("2")), 1),
        ("/1", json!(1), 2),
        ("/1", json!(3602), 3),
        ("/3/0", json!(d("7")), 4),
        ("/4", json!(6), 5),
        ("/3/1", json!(d("c")), 6),
        ("/3/2", json!(d("d")), 6),
    ] {
        let mut row = observed.clone();
        *row.pointer_mut(ptr).unwrap() = v;
        let denied = run(&row).unwrap();
        assert_eq!(denied[3], code);
        assert_eq!(denied[5], false);
        assert_eq!(denied[6], false);
    }
    for (ptr, v) in [
        ("/0/1", json!(0)),
        ("/1", json!(0)),
        ("/2", json!(0)),
        ("/3/2", json!(d("b"))),
        ("/4", json!(8)),
        ("/5", json!(74)),
        ("/6", json!(0)),
        ("/7", json!(d("6"))),
    ] {
        let mut row = observed.clone();
        *row.pointer_mut(ptr).unwrap() = v;
        assert!(run(&row).is_err());
    }
}
