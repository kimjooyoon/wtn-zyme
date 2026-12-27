fn phase_windows() -> Value {
    let window = |run: u64| {
        let jobs = (0u64..4)
            .map(|i| {
                let id = run * 4 + i;
                json!([
                    format!("z{i}"),
                    id,
                    format!("{id:064x}"),
                    [
                        1,
                        "aarch64-unknown-linux-gnu",
                        "Neoverse-N2",
                        "linux",
                        "rustc",
                        64,
                        4096
                    ],
                    [[97, "release", 0, 100, 1000], [160, "test", 0, 0, 100]]
                ])
            })
            .collect::<Vec<_>>();
        json!([["a0".repeat(20), run, 1], jobs])
    };
    json!([55, 3, [window(1), window(2)], null])
}

#[test]
fn phase_costs_need_an_explicit_policy_and_an_exact_job_metric_pair() {
    let mut agent = Agent::open(None).unwrap();
    let mut frame = phase_windows();
    frame[2][1][1][0][4][0] = json!([97, "release", 0, 90, 1100]);
    frame[2][1][1][1][4][0] = json!([97, "release", 0, 103, 970]);
    let observed = agent.request(&frame).unwrap();
    assert!(observed[7].is_null());
    assert_eq!(observed[4], json!([8, 0, 0, 0, 0]));
    assert_eq!(
        observed[5],
        json!([["z1", 97, "release", 103], ["z0", 97, "release", 1100]])
    );
    assert_eq!(observed[6], json!([[7, 0, 1], [7, 1, 0]]));
    assert_eq!(
        observed[8][0],
        json!([
            "z0",
            97,
            "release",
            0,
            [100, 90, 2, null],
            [1000, 1100, 1, null]
        ])
    );
    let pin = &observed[3];
    frame[3] = json!([pin, []]);
    assert_eq!(agent.request(&frame).unwrap()[7], false);
    frame[3] = json!([pin, [["z0", 97, 504, 2, 10], ["z0", 97, 505, 1, 100]]]);
    let pass = agent.request(&frame).unwrap();
    assert_eq!(pass[7], true);
    assert_eq!(pass[9], false);
    assert_ne!(pass[2], observed[2]);
    for (key, expect) in [
        ("ci_delta", json!(pass.as_array().unwrap()[2..8])),
        ("ci_sites", pass[8].clone()),
    ] {
        let call=agent.tool(&json!({"call":"task","args":["run",key,[frame[2],frame[3]]],"tokens":512,"remaining":8192}));
        assert_eq!(call["data"], expect);
    }
    for (ptr, to) in [
        ("/3/1/0/0", json!("z1")),
        ("/3/1/0/3", json!(1)),
        ("/3/1/1/4", json!(99)),
        ("/2/1/1/3/4/1/3", json!(1)),
    ] {
        let mut changed = frame.clone();
        *changed.pointer_mut(ptr).unwrap() = to;
        assert_eq!(agent.request(&changed).unwrap()[7], false);
    }
}

#[test]
fn phase_coverage_never_silently_drops_changes_in_scope() {
    let mut agent = Agent::open(None).unwrap();
    let mut frame = phase_windows();
    frame[3] = json!([agent.request(&frame).unwrap()[3], []]);
    assert_eq!(agent.request(&frame).unwrap()[7], true);
    let runs = &mut frame[2][1][1];
    runs[0][3][2] = json!("Neoverse-V3");
    runs[1][4][0][1] = json!("unrelated");
    runs[2][4][1][0] = json!(161);
    let answer = agent.request(&frame).unwrap();
    assert_eq!(answer[7], false);
    assert_eq!(answer[4], json!([4, 1, 1, 2, 1]));
    assert_eq!(answer[8][0][3], 5);
    assert_eq!(answer[8][2][3], 6);
    assert_eq!(answer[8][5][3], 3);
    assert_eq!(answer[8][6][3], 4);
}

#[test]
fn phase_windows_reject_replay_malformed_jobs_and_invalid_forecast_references() {
    let mut agent = Agent::open(None).unwrap();
    let mut frame = phase_windows();
    let pin = agent.request(&frame).unwrap()[3].clone();
    frame[3] = json!([pin, [["z0", 97, 504, 0, 1]]]);
    for (ptr, to) in [
        ("/2/1/0/1", json!(1)),
        ("/2/1/0/2", json!(0)),
        ("/2/1/1/2/1", json!(4)),
        ("/2/1/1/2/2", frame[2][1][1][3][2].clone()),
        ("/2/1/1/2/2", frame[2][0][1][2][2].clone()),
        ("/2/1/1/1/0", json!("z0")),
        ("/2/1/1/1/3/1", json!("x86_64-unknown-linux-gnu")),
        ("/2/1/1/3/4/1/0", json!(97)),
        ("/2/1/1/3/4/1/2", json!(1)),
        ("/2/1/1/3/4/1/4", json!(0)),
        ("/2/0/1/0/4/0/3", json!(101)),
        ("/3/1/0/1", json!(999)),
        ("/3/1/0/2", json!(506)),
        ("/3/1/0/3", json!(3)),
        ("/3/1", json!([frame[3][1][0], frame[3][1][0]])),
    ] {
        let mut changed = frame.clone();
        *changed.pointer_mut(ptr).unwrap() = to;
        assert!(agent.request(&changed).is_err(), "{ptr}");
    }
}
