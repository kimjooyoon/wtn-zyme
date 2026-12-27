fn selected_frame() -> Value {
    let rev = "aa".repeat(32);
    json!([
        65,
        2,
        rev,
        [0, 6, 9, 12, 0, 9, 9, 7],
        [],
        [1, 7],
        [
            rev,
            null,
            [[1, 0, 3, 3, 0, 1], [2, 1, 2, 2, 1, 4], [3, 2, 4, 4, 0, 3]]
        ],
        null
    ])
}

#[test]
fn selected_supply_demands_the_exact_new_quote_and_never_dispatches() {
    let mut a = Agent::open(None).unwrap();
    let mut frame = selected_frame();
    let result = drive(&mut a, frame.clone());
    assert_eq!(result[2], json!([1, 0, false, false]));
    assert_eq!(result[3], json!([2, 1]));
    assert_eq!(result[4], json!([[9, 6], [9, 6]]));
    assert_eq!(
        task(
            &mut a,
            json!(["run", "selected_supply", &frame.as_array().unwrap()[2..]])
        )["data"],
        json!([result])
    );
    let mut old = json!([65, frame[2], frame[3], frame[4], [frame[6]]]);
    assert!(a.request(&old).is_err());
    let rows = &frame[6][2];
    let q = json!([frame[2], "bb".repeat(32), [rows[2], rows[1]]]);
    old[4] = json!([q]);
    assert_eq!(drive(&mut a, old)[1], json!([1, 0, false]));
    frame[7] = json!([result[5], q]);
    let final_review = drive(&mut a, frame.clone());
    assert_eq!(final_review[2], json!([2, 0, false, false]));
    assert_ne!(final_review[5], result[5]);
    for (path, val) in [
        ("/3/2", json!(8)),
        ("/3/3", json!(14)),
        ("/7/0", json!("0".repeat(64))),
        ("/7/1/0", json!("a0".repeat(32))),
        ("/7/1/1", Value::Null),
        ("/7/1/2/0/0", json!(4)),
        ("/7/1/2/1/2", json!(1)),
        ("/7/1/2/0/3", json!(2)),
        ("/7/1/2/1/1", json!(0)),
    ] {
        let mut bad = frame.clone();
        *bad.pointer_mut(path).unwrap() = val;
        assert_eq!(
            drive(&mut a, bad)[2],
            json!([0, 256, false, false]),
            "{path}"
        );
    }
    frame[6][1] = q[1].clone();
    let mut refresh = frame.clone();
    refresh[7] = Value::Null;
    frame[7][0] = drive(&mut a, refresh)[5].clone();
    assert_eq!(drive(&mut a, frame)[2][1], 256);
}

#[test]
fn selected_supply_replays_in_order_before_removing_any_lines() {
    let mut a = Agent::open(None).unwrap();
    for (path, val, flag) in [
        ("/6/0", json!("ff".repeat(32)), 1),
        ("/3/7", json!(6), 2),
        ("/3/3", json!(11), 4),
        ("/3/4", json!(1), 4),
        ("/3/5", json!(5), 4),
        ("/3/6", json!(5), 4),
        ("/4", json!([[4, 1, 4, 0, 8]]), 4),
        ("/4", json!([[4, 0, 1, 0, 8]]), 32),
        ("/5/0", json!(0), 128),
        ("/5/1", json!(5), 64),
        ("/6/2/2/4", json!(4), 128),
        ("/6/2/1/4", json!(2), 8),
        ("/6/2/2/4", json!(1), 128),
    ] {
        let mut bad = selected_frame();
        *bad.pointer_mut(path).unwrap() = val;
        assert_eq!(
            drive(&mut a, bad),
            json!([65, 2, [0, flag, false, false], [], [], null]),
            "{path}"
        );
    }
    let mut overflow = selected_frame();
    overflow[6][2][0][2] = json!(u64::MAX);
    assert!(a.request(&overflow).is_err());
    let mut high = selected_frame();
    high[5][0] = json!(1u64 << 63);
    high[6][2][0][5] = json!(1u64 << 63);
    high[6][2][1][4] = json!(1u64 << 63);
    high[6][2][2][5] = json!((1u64 << 63) | 2);
    assert_eq!(drive(&mut a, high)[3], json!([2, 1]));
}

#[test]
fn supply_ignores_stranded_outputs_but_keeps_spend_and_rejects_duplicate_lines() {
    let mut a = Agent::open(None).unwrap();
    let rev = "ab".repeat(32);
    let terms = json!([0, 3, 14, 14, 0, 11, 11, 15]);
    let active = json!([[1, 1, 4, 32, 1], [2, 0, 3, 4, 2]]);
    let rapid = json!([3, 3, 7, 7, 0, 2]);
    let quotes = json!([
        [rev, "0".repeat(64), [rapid]],
        [rev, "1".repeat(64), [rapid, [4, 0, 4, 4, 0, 1]]],
        ["f".repeat(64), "2".repeat(64), [rapid]],
        [rev, "3".repeat(64), [[5, 5, 1, 1, 0, 2]]],
        [rev, "4".repeat(64), [[6, 3, 2, 2, 4, 2]]],
        [rev, "5".repeat(64), [[7, 0, 2, 2, 0, 4]]]
    ]);
    let mut req = json!([65, rev, terms, active, quotes]);
    let out = drive(&mut a, req.clone());
    assert_eq!(out[1], json!([1, 5, false]));
    assert_eq!(out[2], json!([7, 1, 2, 2]));
    assert_eq!(
        out[3],
        json!([
            [0, 0, 7, 7, 0],
            [1, 20, 11, 11, 2],
            [2, 1, 7, 7, 0],
            [3, 2, 1, 1, 0],
            [4, 8, 2, 2, 0],
            [5, 0, 2, 2, 0]
        ])
    );
    assert_eq!(
        task(
            &mut a,
            json!(["run", "supply_review", [rev, terms, active, quotes]])
        )["data"],
        json!([out])
    );
    assert_eq!(drive(&mut a, json!([65]))[0], 19);
    req[2] = json!([0, 3, 18, 23, 1, 11, 11, 15]);
    let roomy = drive(&mut a, req.clone());
    assert_eq!(roomy[3][1][1], 16);
    assert_ne!(roomy[4], out[4]);
    req[3] = json!([[1, 1, 4, 32, 1], [2, 0, 3, 4, 2], [8, 0, 2, 0, 4]]);
    assert_eq!(drive(&mut a, req.clone())[1], json!([0, null, false]));
    req[3] = active;
    req[4] = json!([[rev, "3".repeat(64), [[5, 0, 7, 7, 0, 3]]]]);
    assert_eq!(drive(&mut a, req.clone())[1], json!([1, 0, false]));
    for terms in [
        [0, 3, 13, 14, 0, 7, 7, 15],
        [0, 3, 14, 14, 1, 7, 7, 15],
        [0, 3, 14, 14, 0, 6, 7, 15],
        [0, 3, 14, 14, 0, 7, 6, 15],
    ] {
        req[2] = json!(terms);
        assert_eq!(drive(&mut a, req.clone())[1], json!([2, null, false]));
    }
}

#[test]
fn supply_matches_all_closed_supersets_for_three_item_cycles() {
    let mut a = Agent::open(None).unwrap();
    let rev = "1".repeat(64);
    for bits in 0..512 {
        let takes = [bits & 7, (bits >> 3) & 7, bits >> 6];
        let orders = takes
            .iter()
            .enumerate()
            .map(|(j, x)| json!([j, 0, 1, x, 1 << j]))
            .collect::<Vec<_>>();
        for have in [0, 1, 3, 7] {
            let least = (0..8)
                .filter(|s| {
                    have & !s == 0
                        && takes
                            .iter()
                            .enumerate()
                            .all(|(j, x)| x & !s != 0 || s & (1 << j) != 0)
                })
                .fold(7, |x, y| x & y);
            let r = drive(
                &mut a,
                json!([65, rev, [have, 7, 3, 0, 0, 0, 0, 0], orders, []]),
            );
            assert_eq!(r[2][1], least, "{bits} {have}");
            assert_eq!(r[2][3], 7 ^ least);
            assert_eq!(r[1][0], if least == 7 { 0 } else { 2 });
        }
    }
}

#[test]
fn supply_handles_the_last_bit_and_rejects_ambiguous_or_overflowed_inputs() {
    let mut a = Agent::open(None).unwrap();
    let rev = "3".repeat(64);
    let high = 1u64 << 63;
    let terms = json!([0, high, u64::MAX, u64::MAX, 0, u64::MAX, u64::MAX, high]);
    let orders = (1..64)
        .map(|i| json!([i, 0, 1, high, 1]))
        .collect::<Vec<_>>();
    let quotes = json!([[rev, rev, [[64, 63, 1, 0, 0, high]]]]);
    let mut frame = json!([65, rev, terms, orders, quotes]);
    let r = drive(&mut a, frame.clone());
    assert_eq!(r[2][2], high - 1);
    assert_eq!(r[1], json!([1, 0, false]));
    for bad in [
        json!([[1, 0, u64::MAX, 0, 1], [2, 0, 1, 0, 1]]),
        json!([[1, 1, 1, 0, 1], [1, 1, 1, 0, 2]]),
        json!([[64, 0, 1, 0, 1]]),
        json!([[1, 2, 1, 0, 1]]),
        json!([[1, 0, 1, 0, 0]]),
    ] {
        frame[3] = bad;
        assert!(a.request(&frame).is_err());
    }
    frame[3] = json!([]);
    for bad in [
        json!([quotes[0], quotes[0]]),
        json!([[rev, rev, []]]),
        json!([[rev, rev, [[1, 64, 1, 1, 0, 1]]]]),
        json!([[rev, rev, [[1, 0, 1, 1, 0, 1], [1, 0, 2, 2, 0, 2]]]]),
    ] {
        frame[4] = bad;
        assert!(a.request(&frame).is_err());
    }
    frame[4] = json!([[rev, rev, [[64, 63, u64::MAX, 1, 0, high]]]]);
    assert_eq!(drive(&mut a, frame)[3][0][1], 4);
}
