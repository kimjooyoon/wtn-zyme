#[test]
fn cursor_is_a_bounded_heap_comparison_without_authority(){
    let mut agent=fresh();
    let v=all(&mut agent,json!(["show","phase_cursor"]));
    assert_eq!(v[1]["query"],json!(["work","phase_cursor"]));
    assert_eq!(v[1]["probe"],json!([13,101]));
    assert_eq!(v[1]["timing"],1772);
    assert_eq!(v[2]["groups_max"],8);
    assert_eq!(v[2]["fallback"],"sort_edges");
    assert_eq!(v[2]["authority"],json!([]));
    assert_eq!(v[2]["dispatch"],false);
}

#[test]
fn program_task_adapts_the_ir_and_names_the_required_host_without_dispatch() {
    let mut a = fresh();
    let plan = all(&mut a, json!(["show","phase_program"]));
    let host = all(&mut a, json!(["show",plan[1]["host"]]));
    let costs = all(&mut a, json!(["show",host[2]["costs"]]));
    let abi: Value = serde_json::from_str(include_str!("../../../bridge/protocol.json")).unwrap();
    let spec=&abi["matched"]["phase_program"];
    assert_eq!(host[0][2],"needs_bridge");
    assert_eq!(plan[1],spec["plan"]);
    assert_eq!(host[1],spec["host"]);
    assert_eq!(host[2],spec["limits"]);
    assert_eq!(costs[1],spec["costs"]);
    assert!(abi["argv"].as_array().unwrap().contains(&host[1]["argv"]));
    assert_eq!(host[1]["dispatch"],false);
    let mut q=plan[2]["example"].clone();
    for (i,rows) in [json!([[1,512,512,3]]),json!([[6,1],[3,1]]),q[3].clone()].into_iter().enumerate() {
        q[3]=rows;
        let result = a.request(&q).unwrap();
        assert_eq!(result[1],plan[1]["choose"][i][0]);
        let native=all(&mut a,json!(["show",plan[1]["choose"][i][1]]));
        assert_eq!(native[1]["argv"][0],result[1]);
        assert_eq!(result[6],false);
        let task=a.tool(&json!({"call":"task","args":["run",plan[2]["task"],[q[2],q[3],q[4]]],"tokens":512,"remaining":4096}));
        assert_eq!(task["data"],json!([result]));
    }
}
