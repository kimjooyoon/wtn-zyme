use super::*;

fn id(family: &str) -> &'static str {
    catalog()
        .order
        .iter()
        .find(|s| catalog().items[*s].family == family)
        .unwrap()
}

#[test]
fn optimistic_witness_and_fixed_rejection_cover_every_goal() {
    for k in &catalog().order {
        for (a, b) in [
            ([0, 0, 0], [0, 0, 0]),
            ([2, 128, 0], [1, 128, 0]),
            ([1, 4097, 0], [1, 4096, 0]),
            ([1, 100, 0], [1, 97, 0]),
            ([1, 100, 0], [1, 96, 0]),
            ([2, 500, 0], [1, 501, 0]),
            ([1, 1, 1], [1, 1, 0]),
            ([1, 1, 1], [1, 1, 1]),
            ([u64::MAX; 3], [1, 1, 0]),
        ] {
            let deny = reject(k, a, b);
            for [x, y, z, w] in [
                [1, 1, 1, 1],
                [100, 97, 100, 97],
                [1, 2, 1, 2],
                [1000, 1, 2, 1],
                [u64::MAX, 1, u64::MAX, 1],
            ] {
                let mut before = costs(a, x);
                let mut after = costs(b, y);
                before[3] = z;
                after[3] = w;
                let full = benefit::reject(k, &before, &after);
                if y > x || w > z {
                    assert_eq!(full, Some("regression"), "{k}");
                } else if deny.is_some() || x == u64::MAX {
                    assert_eq!(deny, full, "{k}");
                }
                assert!(deny.is_none() || full.is_some(), "{k}");
            }
        }
    }
}

#[test]
fn input_boundary_is_exact_at_rounding_page_and_unsigned_extremes() {
    let k = id("wtn-zyme#delivery_octets");
    for size in [1, 2, 33, 100, 101, 4095, 4096, 4097, 8193, 25576, u64::MAX] {
        let a = [1, size, 0];
        let max = limit(Measure::Input, a).as_u64().unwrap();
        assert!(max < size);
        assert!(reject(k, a, [1, max, 0]).is_none());
        assert_eq!(reject(k, a, [1, max + 1, 0]), Some("no_benefit"));
    }
    assert_eq!(limit(Measure::Input, [1, 100, 0]), 96);
    assert_eq!(limit(Measure::Input, [1, 4097, 0]), 4096);
    assert_eq!(limit(Measure::Time, [1, 4097, 0]), "measure");
    assert!(limit(Measure::Calls, [0, 4097, 0]).is_null());
}

#[test]
fn forecasts_never_fill_in_missing_measurements_or_grant_authority() {
    let k = id("wtn-zyme#consumption_check");
    for (a, b, why) in [
        ([2, 100, 0], [1, 20, 0], json!("no_benefit")),
        ([2, 100, 1], [1, 20, 1], json!("regression")),
        ([2, 100, 1], [1, 20, 0], Value::Null),
    ] {
        let ans = benefit::forecast(&json!([k, a, b])).unwrap();
        assert_eq!(ans[0]["reject"], why);
        assert_eq!(ans[0]["dispatch"], false);
        assert_eq!(ans[0]["promote"], false);
        assert_eq!(ans[0]["hypothetical"], true);
        assert_eq!(ans[1][2], json!(a));
        assert_eq!(
            ans[2][1][0][1],
            if a[2] == 0 { Value::Null } else { json!(0) }
        );
    }
    for malformed in [
        json!([k, [0, 1, 0], [1, 1, 2, 3, 0]]),
        json!([k, [1, 2, -1], [1, 1, 0]]),
        json!([k, [1, null, 1], [1, 1, 0]]),
        json!(["unknown", [0, 1, 0], [0, 1, 0]]),
    ] {
        assert!(benefit::forecast(&malformed).is_none());
    }
}

#[test]
fn old_receipt_and_fresh_skip_link_to_their_own_subject() {
    let mut g = Graph::default();
    let key = id("wtn-zyme#consumption_check");
    let digest = "a".repeat(64);
    g.trials.insert(
        key.into(),
        json!({"subject":digest,"before":[2,4097,200,400,0],
    "after":[1,20,1,1,0],"profile":{"spread":[]},"hold":"inconclusive"}),
    );
    let inspect = |g: &Graph| g.work_rows(&json!(["screen", key])).unwrap();
    let v = inspect(&g);
    assert_eq!(v[0][1], "no_benefit");
    assert_eq!(v[1][1], format!("trial/{digest}"));
    assert_eq!(v.last().unwrap()[1], "baseline_saturated");
    assert_eq!(
        g.work_rows(&json!("screen")).unwrap()[0]["retime_blocked"],
        1
    );
    g.trials.clear();
    let subject = format!("column/{digest}");
    let c = json!([
        "columns",
        key,
        [key, "use_payment", 840, [1, 20, 0], 1, [600, 200, 80]],
        null,
        null,
        subject,
        "wtn_replay",
        {},
        [110, "no_benefit", "no_benefit", 500]
    ]);
    g.ledger = Some(json!([c]));
    assert_eq!(inspect(&g)[1][1], subject);
    assert_eq!(g.work_rows(&json!("screen")).unwrap()[0]["fixed_hold"], 1);
    for wrong in [
        json!(["screen", key, 1]),
        json!(["screen", "unknown"]),
        json!(["screen"]),
    ] {
        assert!(g.work_rows(&wrong).is_none());
    }
}
