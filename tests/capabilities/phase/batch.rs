include!("program.rs");
include!("ingest.rs");
include!("source.rs");
include!("refresh.rs");

#[test]
fn mixed_windows_are_discoverable_and_pure_for_both_compiler_paths() {
    let mut a = fresh();
    let plan = all(&mut a, json!(["show", "phase_batch"]));
    let host = all(&mut a, json!(["show", plan[1]["host"]]));
    let cost = all(&mut a, json!(["show", host[2]["costs"]]));
    let abi: Value = serde_json::from_str(include_str!("../../../bridge/protocol.json")).unwrap();
    let spec = &abi["matched"]["phase_batch"];
    assert_eq!(host[0][2], "needs_bridge");
    assert_eq!(host[1]["compile"], plan[0][0]);
    assert_eq!(host[1]["argv"], spec["argv"]);
    assert!(abi["argv"].as_array().unwrap().contains(&spec["argv"]));
    assert_eq!(spec["compile"], plan[1]["wire"]);
    assert_eq!(spec["out"], plan[1]["out"]);
    assert_eq!(spec["ranges"], plan[1]["ranges"]);
    assert_eq!(cost[1]["query"], json!(["work", "phase_batch"]));
    assert_eq!(cost[1]["probe"], json!([13, 97]));
    assert_eq!(
        cost[1]["pairs"],
        json!(["work", ["pairs", "phase_batch", "holdout", 0]])
    );
    assert_eq!(
        all(&mut a, json!(["show", plan[1]["alternative"][2]]))[1]["bridge"],
        126
    );
    for (rows, expected) in [
        (plan[2]["example"][3].clone(), 127),
        (json!([[0, 64, 64, 8]]), 126),
    ] {
        let q = json!([64, 127, "a".repeat(64), rows, 4096]);
        let result = a.request(&q).unwrap();
        assert_eq!(result[1], expected);
        assert_eq!(result[6], false);
        if expected == 127 {
            assert_eq!(result[2][0], 6);
            assert_eq!(result[2][1], json!([0, 16]));
            assert_eq!(result[2][2][2], 28);
            assert_eq!(result[2][2][3], 14);
        }
        let task=a.tool(&json!({"call":"task","args":["run",plan[2]["task"],[q[2],q[3],q[4]]],"tokens":512,"remaining":4096}));
        assert_eq!(task["data"], json!([result]));
    }
}
