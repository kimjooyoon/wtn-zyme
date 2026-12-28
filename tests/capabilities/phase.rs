#[test]
fn phase_scan_is_discoverable_compilable_and_authority_free() {
    use wtn_zyme::book::phase::{Plan, seal};
    let mut a = fresh();
    let shown = all(&mut a, json!(["show", "phase_scan"]));
    let plan = &shown[1];
    let host = all(&mut a, json!(["show", plan["host"]]));
    assert_eq!(host[0][2], "needs_bridge");
    assert_eq!(host[1]["compile"], shown[0][0]);
    let abi: Value = serde_json::from_str(include_str!("../../bridge/protocol.json")).unwrap();
    let def = &abi["matched"]["phase"];
    assert!(abi["argv"].as_array().unwrap().contains(&host[1]["argv"]));
    assert_eq!(host[1]["argv"], def["argv"]);
    for key in ["mask", "out"] {
        assert_eq!(shown[2][key], def[key]);
    }
    assert_eq!(plan["max"], def["max"]);
    assert_eq!(plan["wire"], def["compile"]);
    let mut q = plan["example"].clone();
    let result = a.request(&q).unwrap();
    let task=a.tool(&json!({"call":"task","args":["run",plan["task"],[q[2],q[3],q[4],q[5]]],"tokens":512,"remaining":4096}));
    assert_eq!(task["data"], json!([result]));
    assert_eq!(result[6], false);
    assert_eq!(result[2], json!([7, 32768, 32768, [1, 65535]]));
    let bytes = hex::decode(result[5].as_str().unwrap()).unwrap();
    let program = Plan::open(&bytes, &seal(&bytes)).unwrap();
    assert_eq!(program.segments().count(), 32768);
    assert_eq!(result[4], hex::encode(seal(&bytes)));
    q[5] = 89.into();
    let limited = a.request(&q).unwrap();
    assert!(limited[5].is_null());
    assert_eq!(limited[4], result[4]);
    q[2] = json!("b".repeat(64));
    assert_ne!(a.request(&q).unwrap()[4], result[4]);
    q[4] = json!([[0, -1, 2, 1]]);
    assert!(a.request(&q).is_err());
}
