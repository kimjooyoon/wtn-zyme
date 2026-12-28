include!("minimize.rs");

#[test]
fn phase_lowering_query_binds_exact_task_and_shared_costs() {
    let mut a = fresh();
    let plan = all(&mut a, json!(["show", "phase_lowering"]));
    let costs = all(&mut a, json!(["show", plan[1]["costs"]]));
    assert_eq!(costs[1]["probe"], json!([13, 103]));
    assert_eq!(
        costs[1]["pairs"],
        json!(["work", ["pairs", "phase_lowering", "holdout", 0]])
    );
    assert_eq!(costs[2]["host_costs"], 1772);
    assert_eq!(plan[1]["authority"], json!([]));
    let mut q = plan[2]["example"].clone();
    for (i, rows) in [
        json!([[1, 512, 512, 3]]),
        json!([[6, 1], [3, 1]]),
        q[3].clone(),
    ]
    .into_iter()
    .enumerate()
    {
        q[3] = rows;
        let answer = a.request(&q).unwrap();
        let mut old = q.clone();
        old[1] = plan[1]["same_reply_as"].clone();
        assert_eq!(a.request(&old).unwrap(), answer);
        assert_eq!(answer[1], plan[1]["out_op"][i]);
        assert_eq!(answer[6], false);
        let ticket=a.tool(&json!({"call":"task","args":["run",plan[2]["task"],[q[2],q[3],q[4]]],"tokens":512,"remaining":4096}));
        assert_eq!(ticket["data"], json!([answer]));
    }
}
