#[test]
fn reference_admission_binds_every_executable_clock_and_source_to_two_cold_runs() {
    let mut a = Agent::open(None).unwrap();
    let allow: Value = serde_json::from_str(include_str!("../../ci/references.json")).unwrap();
    let spec: Value = serde_json::from_str(include_str!("../../ci/supply.json")).unwrap();
    let page = a.tool(&json!({"call":"find","args":["show","ci_reference"],"remaining":16384}));
    assert_eq!(page["data"][0][0], 688, "{page}");
    assert!(page["next"].is_null(), "{page}");
    assert_eq!(page["data"][1]["dispatch"], false);
    let mut keys = std::collections::BTreeSet::new();
    for group in allow.as_array().unwrap() {
        let scope = json!([group[0], group[1]]);
        assert_eq!(
            scope[1],
            json!([
                spec["repo"],
                [
                    spec["source"][0],
                    spec["source"][1],
                    spec["delivery"]["source"][1],
                    spec["selected"]["source"][1]
                ],
                spec["lock"],
                spec["selected"]["lock"]
            ])
        );
        let files = &group[2];
        let go = |now| json!([55, 4, scope, [100, now, files]]);
        let check = go(3699);
        let out = a.request(&check).unwrap();
        assert!(keys.insert(out[2].as_str().unwrap().to_owned()));
        assert_eq!(out[3], 0);
        assert_eq!(out[4], 0);
        assert_eq!(out[5], json!([group[3][0][0][1], group[3][1][0][1]]));
        assert_eq!(out[6], false);
        assert_eq!(
            a.request(&json!([63, ["run", "ci_reference", [scope, check[3]]]]))
                .unwrap()[1]["data"][0],
            out
        );
        let absent = a.request(&json!([55, 4, scope, null])).unwrap();
        assert_eq!(absent[2], out[2]);
        assert_eq!(absent[3], 2);
        for (now, reason) in [(99, 3), (100, 0), (3700, 4), (3701, 4)] {
            assert_eq!(a.request(&go(now)).unwrap()[3], reason);
        }
        for mask in 1..16 {
            let mut change = check.clone();
            for i in 0..4 {
                if mask & (1 << i) != 0 {
                    change[3][2][i] = files[(i + 1) % 4].clone();
                }
            }
            let bad = a.request(&change).unwrap();
            assert_eq!(bad[3], 5);
            assert_eq!(bad[4], mask);
        }
        for path in [
            "/2/0/2",
            "/2/0/3",
            "/2/0/4",
            "/2/1/1/0/0",
            "/2/1/1/1/1",
            "/2/1/1/2/0",
            "/2/1/1/3/1",
            "/2/1/2",
            "/2/1/3",
        ] {
            let mut changed = check.clone();
            let point = changed.pointer_mut(path).unwrap();
            *point = json!("0".repeat(point.as_str().unwrap().len()));
            let bad = a.request(&changed).unwrap();
            assert_eq!(bad[3], 1);
            assert!(bad[2].is_null());
        }
        for observation in [
            json!([]),
            json!([1, 1, []]),
            json!([-1, 2, files]),
            json!([1, 1.0, files]),
            json!([1, 2, files, 1]),
        ] {
            assert!(a.request(&json!([55, 4, scope, observation])).is_err());
        }
    }
    assert!(keys.len() >= 2);
}

#[test]
fn reference_restore_only_precedes_the_same_pinned_main_phase() {
    let mut a = Agent::open(None).unwrap();
    for mode in [1, 2, 3] {
        let command = a.request(&json!([30, mode])).unwrap();
        let product = a.request(&command).unwrap();
        for (key, job) in product[3]["jobs"].as_object().unwrap() {
            let steps = job["steps"].as_array().unwrap();
            let find = |tag: &str| steps.iter().position(|s| s["name"] == tag);
            assert_eq!(
                find("reference.key").is_some(),
                find("recovery.pair").is_some(),
                "{key}"
            );
            assert_eq!(
                find("reference.store").is_some(),
                find("recovery.pair").is_some(),
                "{key}"
            );
            if let Some(at) = find("recovery.pair") {
                assert_eq!(find("reference.key"), Some(at - 2));
                assert_eq!(find("reference.store"), Some(at - 1));
                assert_eq!(
                    steps[at - 2]["if"],
                    "github.event_name == 'push' && github.ref == 'refs/heads/main'"
                );
                assert_eq!(steps[at - 1]["if"], "steps.reference.outputs.key != ''");
                assert_eq!(steps[at - 1]["with"]["path"], "target/wtn-refs");
                assert_eq!(steps[at - 1]["uses"], steps[2]["uses"]);
            }
        }
    }
}
