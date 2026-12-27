#[test]
fn retained_discovery_requires_the_bound_review_even_if_a_legacy_host_fits() {
    let mut a = fresh();
    let review = all(&mut a, json!(["show", "retained_scope"]));
    let plan = all(&mut a, json!(["show", review[1]["next"]]));
    let evidence = all(&mut a, json!(["show", plan[2]["cost"]]));
    assert_eq!(evidence[1]["lookup"], json!(["batch", "retained", 2048]));
    assert_eq!(plan[1]["review"], review[0][0]);
    let rev = "a".repeat(64);
    let writes = json!([3, 1, [], [[2, 9, 0, 100]]]);
    let grant = json!([5, 9, 9, 0, 0, 0, 0, 100, 100, 1]);
    let task = |a: &mut Agent, recipe: &Value, args: Value| {
        a.tool(&json!({"call":"task","args":["run",recipe,args],"tokens":2048,"remaining":8192}))
    };
    for (n, mode) in [(1, 78), (2, 78), (3, 101), (17, 101)] {
        let reads = json!([2, n, [[9]]]);
        let view = task(
            &mut a,
            &review[1]["task"],
            json!([rev, writes, reads, grant]),
        );
        let bound = &view["data"][0];
        assert_eq!(
            bound,
            &a.request(&json!([64, 102, rev, writes, reads, grant]))
                .unwrap(),
            "{view}"
        );
        assert_eq!(bound[4], 0);
        let compile = |a: &mut Agent, q: &Value, ask: &Value, g: &Value| {
            task(a, &plan[1]["task"], json!([q, rev, writes, ask, g]))
        };
        let reply = compile(&mut a, bound, &reads, &grant);
        let frame = a.request(&json!([64, mode, rev, writes, reads])).unwrap();
        assert_eq!(reply["data"], json!([frame, true, true, true, true]), "{reply}");
        let host = plan[2]["host"]
            .as_array()
            .unwrap()
            .iter()
            .find(|link| link[0] == mode)
            .unwrap();
        let schema = all(&mut a, json!(["show", host[1]]));
        assert_eq!(schema[1]["argv"][0], mode, "{schema:?}");
        if mode == 101 {
            assert_eq!(schema[1]["uncertain"], json!([21, "reconcile"]));
            for key in ["dispatch", "retry"] {
                assert_eq!(schema[1][key], false);
            }
        }
        let changed = json!([2, n + 1, [[9]]]);
        let mut deficient = grant.clone();
        deficient[7] = json!(99);
        let deficit = a
            .request(&json!([64, 102, rev, writes, reads, deficient]))
            .unwrap();
        for bad in [
            compile(&mut a, bound, &changed, &grant),
            compile(&mut a, &deficit, &reads, &deficient),
        ] {
            assert_eq!(bad["fault"], "integrity", "{bad}");
            assert!(bad.get("data").is_none());
        }
    }
}
