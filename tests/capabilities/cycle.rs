#[test]
fn cycle_discovery_compiles_without_running_the_host() {
    let mut a = fresh();
    let show = all(&mut a, json!(["show", "cycle_reads"]));
    let how = &show[1];
    let bridge = all(&mut a, json!(["show", how["host"]]));
    assert_eq!(bridge[0][2], "needs_bridge");
    assert_eq!(bridge[1]["compile"], show[0][0]);
    assert_eq!(bridge[1]["argv"], json!([77, "dir"]));
    let abi: Value = serde_json::from_str(include_str!("../../bridge/protocol.json")).unwrap();
    let spec: Value = serde_json::from_str(include_str!("../../src/checks/graph.json")).unwrap();
    let key = bridge[1]["schema"]
        .as_str()
        .unwrap()
        .strip_prefix("bridge/protocol.json#")
        .unwrap();
    assert_eq!(abi.pointer(key).unwrap()["compare"], spec["cycle"]["wire"]);
    assert_eq!(spec["cycle"]["arms"][2], bridge[1]["bridge"]);
    let q = &how["example"];
    let compiled = a.request(q).unwrap();
    let v = a.tool(&json!({"call":"task","args":["run",how["task"],[q[2],q[3]]],"tokens":512,"remaining":4096}));
    assert_eq!(v["data"], json!([compiled]));
    assert_eq!(compiled[4].as_str().unwrap().len(), 40);
    assert_eq!(how["dispatch"], false);
    assert_eq!(bridge[1]["retry"], false);
    for key in ["cycle_reads", "wtn_snapshot_cycle"] {
        let page = a.tool(&json!({"call":"find","args":["show",key],"remaining":4096}));
        assert_eq!(page["next"], Value::Null, "{page}");
        assert_eq!(page["n"], 2);
    }
}
