#[test]
fn claim_scope_is_bounded_and_a_bond_is_part_of_the_seal() {
    use wtn_zyme::book::program::Program;
    let mut a = Agent::open(None).unwrap();
    let pin = [11; 32];
    let rev = hex::encode(pin);
    let writes = json!([3, 3, [[8, 8, 50, 12]], [[8, 9, [51, 1], [8, 4]]]]);
    let reads = json!([2, 3, [[10], [4, 5]]]);
    let q = json!([64, 80, rev, writes, reads]);
    let compiled = drive(&mut a, q.clone());
    let grant = [257u64, 4, 10, 50, 52, 0, 0, 32, 12, 3];
    let review = drive(&mut a, json!([64, 81, rev, writes, reads]));
    assert_eq!(review[3], json!(grant));
    assert!(review[4].is_null());
    let tag = hex::decode(compiled[1][3].as_str().unwrap())
        .unwrap()
        .try_into()
        .unwrap();
    let frame = compiled[3].as_str().unwrap().as_bytes();
    let p = Program::open_claims(&pin, &tag, frame).unwrap();
    assert!(p.covers(&grant));
    assert_eq!(
        p.claims().collect::<Vec<_>>(),
        [[8, 8, 50, 12], [8, 9, 51, 8], [8, 9, 52, 12]]
    );
    assert!(Program::open(&pin, &tag, frame).is_err());
    assert!(Program::open_claims(&[0; 32], &tag, frame).is_err());
    for (i, x) in [
        (0, 256),
        (0, 1),
        (1, 5),
        (2, 9),
        (3, 51),
        (4, 51),
        (7, 31),
        (8, 11),
        (9, 2),
    ] {
        let mut bad = grant;
        bad[i] = x;
        assert!(!p.covers(&bad));
        let preview = drive(&mut a, json!([64, 81, rev, writes, reads, bad]));
        assert_eq!(preview[4], 1u64 << i);
    }
    let (text, ids) = p.into_parts();
    assert_eq!(text, "claim c50 a8\nclaim c51 a9\nclaim c52 a9\n");
    assert_eq!(
        ids.collect::<Vec<_>>(),
        [(10, None), (4, Some(5)), (10, None)]
    );
    let mut changed = q.clone();
    changed[3][2][0][3] = json!(16);
    let other = drive(&mut a, changed);
    assert_ne!(compiled[1], other[1]);
    assert!(Program::open_claims(&pin, &tag, other[3].as_str().unwrap().as_bytes()).is_err());
    for mode in [74, 76, 78, 79] {
        assert!(a.request(&json!([64, mode, rev, writes, reads])).is_err());
    }
    for bad in [
        json!([3, 2, [], [[8, 2, 4, 8]]]),
        json!([3, 2, [[8, 1, 4, 8]], [[8, 2, 4, 8]]]),
        json!([3, 1, [], [[8, 1, 1, 9]]]),
        json!([3, 1, [], [[8, 1, 1, 4]]]),
        json!([3, 1, [], [[8, 1, 1, 4000000004u64]]]),
        json!([3, 1, [], [[5, 1, 1, 8]]]),
        json!([3, 2, [], [[8, 1, [65535, 1], 8]]]),
        json!([3, 2, [[2, 1, 0, 8]], [[8, 2, 4, 8]]]),
    ] {
        assert!(a.request(&json!([64, 80, rev, bad, reads])).is_err());
    }
    let max = json!([3, 65536, [], [[8, 65535, [0, 1], 4000000000u64]]]);
    let peak = drive(&mut a, json!([64, 80, rev, max, reads]));
    assert_eq!(peak[2][1], 65536 * 4_000_000_000u64);
    assert!(peak[2][3].as_u64().unwrap() > 1000 * peak[3].as_str().unwrap().len() as u64);
}

#[test]
fn claim_review_is_discoverable_and_required_before_task_expansion() {
    let mut a = Agent::open(None).unwrap();
    for id in 676..=679 {
        let page = a.tool(&json!({"call":"find","args":["show",id],"remaining":8192}));
        assert_eq!(page["data"][0][0], id, "{page}");
        assert!(page["next"].is_null(), "{page}");
        assert_eq!(page["data"][1]["dispatch"], false);
        assert_eq!(page["data"][1]["retry"], false);
    }
    let rev = "aa".repeat(32);
    let writes = json!([3, 4, [], [[8, 2, [0, 1], 40]]]);
    let reads = json!([2, 1, [[2]]]);
    let grant = json!([257, 2, 2, 0, 3, 0, 0, 160, 40, 4]);
    let review = drive(
        &mut a,
        json!([63, ["run", "claim_scope", [rev, writes, reads, grant]]]),
    );
    let id = &review[1]["ref"];
    let request =
        json!([63,["scoped","claim_commit",[{"2":[id,0]},rev,writes,reads,grant],[[0,[id,0]]]]]);
    let result = drive(&mut a, request.clone());
    assert_eq!(
        result[1]["data"][0],
        drive(&mut a, json!([64, 80, rev, writes, reads])),
        "{result}"
    );
    let mut changed = request;
    changed[1][2][3][2][0][0] = json!(3);
    assert_eq!(drive(&mut a, changed)[1]["fault"], "integrity");
}

#[test]
fn claim_selection_rejects_mismatched_output_grant_size_and_holdout() {
    let mut a = Agent::open(None).unwrap();
    let rev = "10".repeat(32);
    let q = json!([64, 80, rev, [3, 2, [], [[8, 2, [0, 1], 40]]], [2, 1, [[2]]]]);
    let frame = drive(&mut a, q.clone());
    let grant = json!([257, 2, 2, 0, 1, 0, 0, 80, 40, 2]);
    let exe = json!([[100, "11".repeat(32)], [97, "12".repeat(32)]]);
    let out = json!([
        [40 + frame[2][3].as_u64().unwrap(), "13".repeat(32)],
        [200, "14".repeat(32)]
    ]);
    let scope = json!([q, grant, frame[1][3], exe, [40, rev], [out, out]]);
    let m = |n: u64, r: u64| json!([vec![n; 20], vec![r; 5]]);
    let req = json!([
        67,
        4,
        scope,
        [[m(100, 100), m(97, 103)], [m(200, 100), m(194, 103)]]
    ]);
    let r = drive(&mut a, req.clone());
    assert_eq!(r[2], 1);
    assert_eq!(r[6], false);
    let task = drive(&mut a, json!([63, ["run", "claim_route", [scope, req[3]]]]));
    assert_eq!(task[1]["data"][0], r);
    for path in [
        "/2/0/4/2/0/0",
        "/2/1/7",
        "/2/2",
        "/2/4/0",
        "/2/5/1/0/0",
        "/2/5/1/1/1",
        "/3/1/0/1/0",
    ] {
        let mut bad = req.clone();
        *bad.pointer_mut(path).unwrap() = json!(0);
        assert!(a.request(&bad).is_err(), "{path}");
    }
    let mut same = req.clone();
    same[3][1] = same[3][0].clone();
    assert!(a.request(&same).is_err());
    let mut slow = req;
    slow[3][1][1][1][1] = json!(104);
    let r = drive(&mut a, slow);
    assert_eq!(r[2], 0);
    assert_eq!(r[3], json!([0, 1]));
}
