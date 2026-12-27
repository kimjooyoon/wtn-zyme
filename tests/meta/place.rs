fn placement_records() -> Value {
    let sample = |run| {
        json!([
            "ab".repeat(20),
            run,
            1,
            "ubuntu-24.04-arm",
            [[1, 200], [2, 520], [3, 220], [4, 510]],
            [[1095, 1, 180], [1216, 3, 60], [1217, 3, 40], [1218, 3, 30]]
        ])
    };
    json!([55, 2, [sample(11), sample(12)]])
}

#[test]
fn placement_rejects_duplicate_partial_or_aliased_records_and_losing_holdouts() {
    let mut agent = Agent::open(None).unwrap();
    let frame = placement_records();
    let result = agent.request(&frame).unwrap();
    let invocation = agent.tool(
        &json!({"call":"task","args":["run","ci_place",[frame[2]]],"tokens":512,"remaining":4096}),
    );
    assert_eq!(invocation["data"], json!([result]));
    assert_eq!(result[2], json!([0, 2]));
    assert_eq!(result[3][0][1], json!([380, 340, 350, 380]));
    assert_eq!(result[6], false);
    for (pointer, replace) in [
        ("/2/1/1", json!(11)),
        ("/2/1/3", json!("macos-15")),
        ("/2/1/4/1/1", json!(180)),
        ("/2/1/4/2/0", json!(2)),
        ("/2/0/5/1/1", json!(2)),
        ("/2/0/5/3/0", json!(1216)),
        ("/2/0/5/2/2", json!(u64::MAX)),
        ("/2/0/5/0/2", json!(0)),
        ("/2/1/5", json!([])),
    ] {
        let mut bad = frame.clone();
        *bad.pointer_mut(pointer).unwrap() = replace;
        assert!(agent.request(&bad).is_err());
    }
    for seconds in [325, 380, 530] {
        let mut worse = frame.clone();
        worse[2][1][4][0][1] = json!(seconds);
        let plan = agent.request(&worse).unwrap();
        assert_eq!(plan[2], json!([1, 3]));
        assert_eq!(plan[4], 10000);
    }
    let mut edge = frame;
    edge[2][1][4][0][1] = json!(324);
    let better = agent.request(&edge).unwrap();
    assert_eq!(better[2], json!([0, 2]));
    assert_eq!(better[4], 9693);
}

#[test]
fn workflow_owns_each_movable_phase_once_on_both_runner_paths() {
    let mut agent = Agent::open(None).unwrap();
    let ops = agent.request(&json!([30])).unwrap();
    let place = agent
        .request(&json!([55, 2, ops[1][32][3]["placement"]]))
        .unwrap();
    for mode in [1, 3] {
        let req = agent.request(&json!([30, mode])).unwrap();
        let out = agent.request(&req).unwrap();
        for group in ["l", "z"] {
            let mut proof = Vec::new();
            let mut names = std::collections::BTreeSet::new();
            for i in 0..4 {
                let job = format!("{group}{i}");
                let steps = out[3]["jobs"][&job]["steps"].as_array().unwrap();
                for (j, step) in steps.iter().enumerate() {
                    if let Some(call) = step["run"]
                        .as_str()
                        .and_then(|c| c.strip_prefix("sh ci/observe.sh "))
                    {
                        let id = call.split_once(' ').unwrap().0.parse::<u64>().unwrap();
                        if id >= 1056 && id != 1120 {
                            assert!(names.insert(id));
                        }
                    }
                    let pair = match step["name"].as_str() {
                        Some("recovery.pair") => (0, 1095),
                        Some("proof.revision") => (1, 1216),
                        Some("proof.choice") => (1, 1217),
                        Some("proof.approval") => (1, 1218),
                        _ => continue,
                    };
                    assert_eq!(place[2][pair.0], i);
                    assert_eq!(
                        step["run"],
                        format!(
                            "sh ci/observe.sh {} {}",
                            pair.1,
                            step["name"].as_str().unwrap()
                        )
                    );
                    assert!(steps[..j].iter().any(|s| s["name"] == "manifest"));
                    if pair.0 == 1 {
                        assert!(steps[..j].iter().any(|s| s["name"] == "sources"));
                        assert!(steps[..j].iter().any(|s| s["name"] == "lean.install"));
                    }
                    assert!(steps[j + 1..].iter().any(|s| s["name"] == "cost"));
                    proof.push(pair.1);
                }
            }
            assert_eq!(proof, [1095, 1216, 1217, 1218]);
        }
    }
}
