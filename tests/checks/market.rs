#[test]
fn market_order_approval_and_samples_are_bound_together() {
    let mut a = Agent::open(None).unwrap();
    for id in (713..=717).chain([723]) {
        let v = a.tool(&json!({"call":"find","args":["show",id],"remaining":8192}));
        assert_eq!(v["data"][0][0], id, "{v}");
        for key in ["dispatch", "retry"] {
            assert_eq!(v["data"][1][key], false, "{v}");
        }
        assert!(v["next"].is_null());
    }
    let rev = "ac".repeat(32);
    let policy = [7, 2, 0, 9, 64, 40, 3];
    let mut rows = [[8, 8, 0], [2, 12, 1], [1, 8, 1], [3, 20, 0], [4, 48, 0]];
    let draft = drive(&mut a, json!([64, 90, rev, policy, 64, rows]));
    rows.reverse();
    let task = drive(
        &mut a,
        json!([63, ["run", "claim_pick", [rev, policy, 64, rows]]]),
    );
    assert_eq!(task[1]["data"][0], draft, "{task}");
    let grant = json!([259, 7, 7, 0, 9, 0, 0, 28, 12, 3]);
    let tag = &draft[2][3];
    assert_eq!(draft[3][2], grant);
    assert_eq!(draft[3][3], json!([4, 2, 64, 20, 36]));
    let request = json!([64, 91, draft, tag, grant]);
    let compiled = drive(&mut a, request.clone());
    assert_eq!(compiled[2], json!([3, 28, 1, 36, 47]));
    assert_eq!(compiled[3], serde_json::to_string(&draft).unwrap());
    let result = drive(
        &mut a,
        json!([63,["scoped","claim_review",[{"2":[task[1]["ref"],0]},tag,grant],[[0,[task[1]["ref"],0]]]]]),
    );
    assert_eq!(
        result[1]["data"],
        json!([compiled[1], compiled[2]]),
        "{result}"
    );
    for i in [0, 3, 4, 7, 8, 9] {
        let mut short = request.clone();
        short[4][i] = json!(if i == 3 { 1 } else { 0 });
        assert!(a.request(&short).is_err());
    }
    for i in 0..4 {
        let mut edit = request.clone();
        edit[2][3][i] = Value::Null;
        assert!(a.request(&edit).is_err());
    }
    for bad in [
        json!([]),
        json!([[1, 12, 0], [1, 8, 1]]),
        json!([[1, 10, 1]]),
        json!([[0, 8, 2]]),
        json!([[10, 8, 0]]),
    ] {
        assert!(a.request(&json!([64, 90, rev, policy, 64, bad])).is_err());
    }
    rows[2][2] = 0;
    let changed = drive(&mut a, json!([64, 90, rev, policy, 64, rows]));
    assert_eq!(changed[3][2], grant);
    assert_ne!(changed[3][1], draft[3][1]);
    assert!(a.request(&json!([64, 91, changed, tag, grant])).is_err());

    let out = json!([[76, "13".repeat(32)], [200, "14".repeat(32)]]);
    let exe = json!([[100, "11".repeat(32)], [97, "12".repeat(32)]]);
    let mut l = Vec::new();
    let mut r = Vec::new();
    let mut windows = Vec::new();
    for i in [0, 1] {
        let mut left = vec![[20, 60 + i, 20]; 20];
        left.extend([[50, 90, 45]; 5]);
        let mut right = vec![[20, 60 + i]; 20];
        right.extend([[90, 60]; 5]);
        l.push(left);
        r.push(right);
        windows.push(json!([
            [vec![100 + i; 20], vec![90; 5]],
            [vec![80 + i; 20], vec![90; 5]]
        ]));
    }
    let route = json!([
        67,
        4,
        [request, grant, tag, exe, [40, rev], [out, out], [90, l, r]],
        windows
    ]);
    assert_eq!(drive(&mut a, route.clone())[2], 1);
    for (side, j, bad) in [
        (1, 0, json!([60, 40])),
        (1, 20, json!([90, 99, 4])),
        (2, 3, json!([4, 4])),
        (2, 22, json!([0, 90])),
    ] {
        let mut edit = route.clone();
        edit[2][6][side][0][j] = bad;
        assert!(a.request(&edit).is_err());
    }
    let mut missing = route;
    missing[2].as_array_mut().unwrap().pop();
    assert!(a.request(&missing).is_err());
}

#[test]
fn market_selection_matches_feasible_subsets() {
    use wtn_zyme::book::market::{Offer, Policy};
    let rows: Vec<Offer> = vec![
        (6, 28, 0),
        (2, 8, 1),
        (0, 12, 1),
        (1, 8, 0),
        (3, 16, 0),
        (5, 12, 1),
        (4, 8, 1),
    ];
    for kind in 0..=2 {
        for step in [8, 12, 32] {
            for count in 1..=rows.len() {
                for cash in (0..=96).step_by(4) {
                    let cap = cash.min(69);
                    let policy = Policy::parse(&json!([7, kind, 0, 6, 69, step, count])).unwrap();
                    let mut best = Vec::new();
                    let rank = |v: &Vec<Offer>| {
                        (
                            std::cmp::Reverse(v.len()),
                            v.iter().map(|p| p.1).sum::<u32>(),
                            v.clone(),
                        )
                    };
                    for bits in 1usize..1 << rows.len() {
                        let mut chosen: Vec<_> = rows
                            .iter()
                            .copied()
                            .enumerate()
                            .filter(|(j, _)| bits & (1 << j) != 0)
                            .map(|(_, r)| r)
                            .collect();
                        if chosen.len() > count
                            || chosen
                                .iter()
                                .any(|&(_, b, s)| b > step || kind != 2 && kind != s)
                        {
                            continue;
                        }
                        chosen.sort_unstable_by_key(|r| (r.1, r.0));
                        if u64::from(rank(&chosen).1) <= cap && rank(&chosen) < rank(&best) {
                            best = chosen;
                        }
                    }
                    let result = policy.choose(&[0; 32], cash, rows.clone());
                    if best.is_empty() {
                        assert_eq!(result.err(), Some((7, 0)));
                    } else {
                        assert_eq!(result.unwrap().offers, best);
                    }
                }
            }
        }
    }
}

#[test]
fn market_boundaries_and_pages_are_exact() {
    use wtn_zyme::book::market::{Policy, review};
    let p = Policy::parse(&json!([
        65535,
        2,
        0,
        65535,
        262144000000000u64,
        4000000000u64,
        65536
    ]))
    .unwrap();
    let rows = (0..=u16::MAX)
        .rev()
        .map(|i| (i, 4000000000, (i % 2) as u8))
        .collect();
    let c = p.choose(&[9; 32], u64::MAX, rows).unwrap();
    let d = &c.draft;
    assert_eq!(d[3][2][7], 262144000000000u64);
    let tag = hex::decode(d[2][3].as_str().unwrap())
        .unwrap()
        .try_into()
        .unwrap();
    let grant = serde_json::from_value(d[3][2].clone()).unwrap();
    review(d, &[9; 32], &tag, &grant).unwrap();
    assert_eq!(
        c.page(65535, 32).unwrap(),
        json!([64, 94, d[2][3], 65535, [[65535, 4000000000u64, 1]], null])
    );
    assert_eq!(c.page(18, 32).unwrap()[5], 50);
    for (i, n) in [(65536, 1), (0, 0), (0, 33)] {
        assert!(c.page(i, n).is_err());
    }
}
