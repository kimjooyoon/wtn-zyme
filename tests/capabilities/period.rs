#[test]
fn discover_period_task_and_follow_its_selected_host() {
    let mut a = fresh();
    let plan = all(&mut a, json!(["show", "period_reads"]));
    let how = &plan[1];
    let rows = &how["example"][3];
    let spec = wtn_zyme::checks::period::contract();
    assert_eq!(how["wire"], spec["contract"]["plan"]);
    let abi: Value = serde_json::from_str(include_str!("../../bridge/protocol.json")).unwrap();
    for (n, mode) in [(3, 77), (4, 77), (5, 98), (65536, 98)] {
        let legacy = a.request(&json!([64, 77, n, rows])).unwrap();
        let compiled = a.request(&json!([64, 98, n, rows])).unwrap();
        assert_eq!(compiled, json!([64, 98, mode, n, 3, legacy[4], false]));
        let task = a.tool(&json!({"call":"task","args":["run",how["task"],[n,rows]],
            "tokens":512,"remaining":4096}));
        assert_eq!(task["data"], json!([compiled]));
        let target = how["host"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v[0] == mode)
            .unwrap();
        let host = all(&mut a, json!(["show", target[1]]));
        assert_eq!(host[0][2], "needs_bridge");
        assert_eq!(host[1]["argv"], json!([mode, "dir"]));
        assert!(abi["argv"].as_array().unwrap().contains(&host[1]["argv"]));
        if mode == 98 {
            assert_eq!(host[1]["compile"], plan[0][0]);
            let decoder = all(&mut a, json!(["show", host[1]["window"]]));
            assert_eq!(decoder[1]["argv"], spec["contract"]["window"]);
            assert_eq!(decoder[1]["input"], target[1]);
            assert_eq!(decoder[1]["authority"], json!([]));
            assert_eq!(decoder[1]["dispatch"], false);
            let prefix = all(&mut a, json!(["show", host[1]["prefix"]]));
            let abi_prefix = &abi["matched"]["period"]["prefix"];
            assert_eq!(prefix[0][2], "needs_bridge");
            assert_eq!(prefix[1]["input"], target[1]);
            assert_eq!(prefix[1]["header_B"], 16);
            assert_eq!(prefix[1]["budget_B"], abi_prefix["range_B"]);
            for key in ["argv", "out", "retry", "dispatch"] {
                assert_eq!(prefix[1][key], abi_prefix[key]);
            }
            assert_eq!(prefix[1]["lookup"], json!(["batch", "period", 2048]));
            assert_eq!(prefix[1]["authority"], json!([]));
        }
    }
    for row in [
        json!([0, rows]),
        json!([2, rows]),
        json!([65537, rows]),
        json!([9, []]),
        json!([5, [[1], [2], [65536]]]),
        json!([7, [[1, -1]]]),
        json!([6, [[1, 0, 1]]]),
    ] {
        let before = a.request(&json!([64, 77, row[0], row[1]])).unwrap_err();
        assert_eq!(
            a.request(&json!([64, 98, row[0], row[1]])).unwrap_err(),
            before
        );
    }
}

#[test]
fn serial_period_costs_distinguish_wire_time_and_memory() {
    let mut a = fresh();
    let view = all(&mut a, json!(["show", "period_costs"]));
    let spec: Value = serde_json::from_str(include_str!("../../src/checks/graph.json")).unwrap();
    let fixed = wtn_zyme::checks::period::contract();
    assert_eq!(view[1]["wire"], fixed["contract"]["score"]);
    let controls: Vec<_> = (0..31)
        .map(|i| json!([i, i % 3, [[2000, 1000], [100, 100], [200, 100]]]))
        .collect();
    let trial = |ns, rss| {
        (0..31)
            .map(|i| json!([i, i % 2, [[1, 1], [ns, rss]]]))
            .collect::<Vec<_>>()
    };
    let request = |ns, rss| {
        json!([
            62,
            18,
            [spec["cycle"]["profiles"][0], controls],
            [fixed["witness"], trial(ns, rss)]
        ])
    };
    let ok = a.request(&request(1, 1)).unwrap();
    assert_eq!(ok[1]["rows"][0]["met_1000x"], json!([true, true]));
    assert_eq!(ok[1]["rows"][1]["met_1000x"], json!([false, false]));
    assert_eq!(ok[1]["choice"], 98);
    for (ns, rss) in [(200, 1), (2, 101)] {
        let held = a.request(&request(ns, rss)).unwrap();
        assert_eq!(held[1]["choice"], 0);
        assert_eq!(held[1]["wire_1000x"], true);
        assert_eq!(held[1]["rows"][1]["after"][0][1], ns + 1);
        assert_eq!(held[1]["rows"][1]["after"][1][1], rss);
        assert_eq!(held[1]["dispatch"], false);
    }
    let mut noisy = request(1, 1);
    noisy[3][1][30][2][1][0] = json!(2);
    let score = a.request(&noisy).unwrap();
    assert_eq!(score[1]["choice"], 0);
    assert_eq!(score[1]["rows"][0]["met_1000x"], json!([false, false]));
    noisy[3][0][1][0] = json!(1);
    assert!(a.request(&noisy).is_err());
}
