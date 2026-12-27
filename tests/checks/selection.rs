#[test]
fn selected_claims_require_an_exact_approved_order_and_grant() {
    let mut a = Agent::open(None).unwrap();
    for id in (704..=707).chain([711, 712]) {
        let page = a.tool(&json!({"call":"find","args":["show",id],"remaining":8192}));
        assert_eq!(page["data"][0][0], id, "{page}");
        assert_eq!(page["data"][1]["dispatch"], false, "{page}");
        assert_eq!(page["data"][1]["retry"], false, "{page}");
        assert!(page["next"].is_null(), "{page}");
    }
    let rev = "ac".repeat(32);
    let pairs = [[9, 8], [1, 36], [4, 52], [7, 12]];
    let plan = drive(&mut a, json!([64, 84, rev, 7, pairs]));
    let task = drive(
        &mut a,
        json!([63, ["run", "claim_select", [rev, 7, pairs]]]),
    );
    assert_eq!(task[1]["data"][0], plan, "{task}");
    let tag = &plan[2][3];
    let grant = json!([259, 7, 7, 1, 9, 0, 0, 108, 52, 4]);
    assert_eq!(plan[3], json!([7, 9, 3, 11, 4]));
    assert_eq!(plan[5], grant);
    let request = json!([64, 85, plan, tag, grant]);
    let built = drive(&mut a, request.clone());
    assert_eq!(built[2], json!([4, 108, 1, 48, 59]));
    let task = drive(
        &mut a,
        json!([63,["scoped","claim_verify",[{"2":[task[1]["ref"],0]},tag,grant],[[0,[task[1]["ref"],0]]]]]),
    );
    assert_eq!(task[1]["data"], json!([built]), "{task}");
    let alt = drive(
        &mut a,
        json!([64, 84, rev, 7, [[9, 36], [1, 8], [4, 52], [7, 12]]]),
    );
    assert_eq!(alt[5], grant);
    assert_ne!(alt[4], plan[4]);
    assert_ne!(alt[2][3], *tag);
    assert!(a.request(&json!([64, 85, alt, tag, grant])).is_err());
    let out = json!([[88, "13".repeat(32)], [200, "14".repeat(32)]]);
    let exe = json!([[100, "11".repeat(32)], [97, "12".repeat(32)]]);
    let costs = |t: u64| json!([vec![t; 20], vec![90; 5]]);
    let route = json!([
        67,
        4,
        [request, grant, tag, exe, [40, rev], [out, out]],
        [[costs(100), costs(95)], [costs(110), costs(98)]]
    ]);
    assert_eq!(drive(&mut a, route.clone())[2], 1);
    let mut direct = route.clone();
    let columns = |t: u64| {
        let mut rows = vec![[10, t]; 20];
        rows.extend([[90, 70]; 5]);
        rows
    };
    direct[2]
        .as_array_mut()
        .unwrap()
        .push(json!([88, [columns(85), columns(88)]]));
    let choice = drive(&mut a, direct.clone());
    assert_eq!(choice[2], 1);
    assert_eq!(choice[5][0][1][3], 97);
    assert_ne!(choice[4], drive(&mut a, route.clone())[4]);
    for bad in [
        json!([30, 30, 35]),
        json!([0, 95]),
        json!([11, 85]),
        json!([u64::MAX, 2]),
    ] {
        let mut row = direct.clone();
        row[2][6][1][0][0] = bad;
        assert!(a.request(&row).is_err());
    }
    direct[2][6][0] = json!(84);
    assert!(a.request(&direct).is_err());
    let mut pipeline = route.clone();
    let parts = |last: u64| {
        let mut rows = vec![[10, 10, last]; 20];
        rows.extend([[90, 70, 80]; 5]);
        rows
    };
    pipeline[2].as_array_mut().unwrap().push(json!([
        84,
        [20, "15".repeat(32)],
        [parts(75), parts(78)]
    ]));
    let measured = drive(&mut a, pipeline.clone());
    assert_eq!(measured[2], 0);
    assert_eq!(measured[5][0][1][3], 117);
    assert_ne!(measured[4], drive(&mut a, route.clone())[4]);
    for path in [
        "/2/6/0",
        "/2/6/1/0",
        "/2/6/1/1",
        "/2/6/2/0/0/2",
        "/2/6/2/1/24/0",
        "/3/0/1/0/1",
    ] {
        let mut bad = pipeline.clone();
        *bad.pointer_mut(path).unwrap() = json!(0);
        assert!(a.request(&bad).is_err(), "{path}");
    }
    for path in [
        "/2/0/2/0",
        "/2/0/2/1",
        "/2/0/2/2/0",
        "/2/0/2/2/3",
        "/2/0/2/3/2",
        "/2/0/2/4",
        "/2/0/2/5/7",
        "/2/0/3",
        "/2/0/4/8",
        "/2/1/0",
        "/2/2",
        "/2/4/1",
        "/2/5/1/1/0",
    ] {
        let mut bad = route.clone();
        *bad.pointer_mut(path).unwrap() = json!(0);
        assert!(a.request(&bad).is_err(), "{path}");
    }
    for (i, value) in [
        (0, 257),
        (0, 258),
        (0, 3),
        (0, 512),
        (1, 8),
        (2, 6),
        (3, 2),
        (4, 8),
        (7, 107),
        (8, 51),
        (9, 3),
    ] {
        let mut bad = request.clone();
        bad[4][i as usize] = json!(value);
        assert!(a.request(&bad).is_err(), "{i}");
    }
}

#[test]
fn selected_claims_replay_all_positions_and_reject_overflow_and_repeat() {
    use wtn_zyme::book::selection::{compile, decode};
    let rev = [23u8; 32];
    for (ids, frame) in [
        (vec![3, 8, 1, 4], "[2,[3,8,1,4]]"),
        (vec![3, 5, 7], "[2,3,2,3]"),
        (vec![9, 6, 3], "[2,9,65533,65536,3]"),
        (
            (0..3500u32).map(|i| (65280 + 537 * i) as u16).collect(),
            "[2,65280,537,65536,3500]",
        ),
        (
            (0..=65535u16).rev().collect(),
            "[2,65535,65535,65536,65536]",
        ),
        ((0..=65535u16).collect(), "[2,0,1,65536]"),
    ] {
        let pairs: Vec<_> = ids
            .iter()
            .map(|&id| (id, 8 + 4 * (u32::from(id).pow(2) % 10819)))
            .collect();
        let bound = compile(rev, 2, &pairs).unwrap();
        assert_eq!(decode(frame.as_bytes(), true).unwrap(), (2, ids));
        let draft = bound.draft().unwrap();
        let mut a = Agent::open(None).unwrap();
        let built = drive(&mut a, json!([64, 85, draft, draft[2][3], draft[5]]));
        assert_eq!(built[3], frame);
        let scope: [u64; 10] = serde_json::from_value(draft[5].clone()).unwrap();
        let tag = hex::decode(draft[2][3].as_str().unwrap())
            .unwrap()
            .try_into()
            .unwrap();
        let encoded = serde_json::to_vec(&draft).unwrap();
        let verify = wtn_zyme::book::selection::approved_frame;
        assert_eq!(
            verify(&encoded, &rev, &tag, &scope).unwrap(),
            frame.as_bytes()
        );
        assert_eq!(verify(&encoded, &[0; 32], &tag, &scope), Err((19, 0)));
        assert!(verify(&encoded, &rev, &[0; 32], &scope).is_err());
        assert!(verify(&encoded, &rev, &tag, &[0; 10]).is_err());
        compile(rev, 2, &pairs)
            .unwrap()
            .authorize(frame.as_bytes(), &tag, &scope)
            .unwrap();
    }
    for bad in [
        "[2,1,4,0,3]",
        "[2,0,5,5,3]",
        "[2,5,1,5,3]",
        "[2,0,0,5,3]",
        "[2,0,1,65537,2]",
        "[2,0,1,4,5]",
        "[2,0,1,65536,0]",
        "[2,1,1,65536]",
        "[2,[1,2]]\n",
        "[2,[]]",
    ] {
        assert!(decode(bad.as_bytes(), true).is_err(), "{bad}");
    }
    assert!(decode(b"[2,0,1,3,3]", false).is_err());
    let (_, ids) = decode(b"[2,0,2,4,3]", true).unwrap();
    let repeat: Vec<_> = ids.iter().map(|&id| (id, 8)).collect();
    assert_eq!(compile(rev, 2, &repeat).err(), Some((27, 2)));
    for bad in [
        vec![],
        vec![(1, 0)],
        vec![(1, 10)],
        vec![(1, 4_000_000_004)],
        vec![(1, 8); 65537],
    ] {
        assert!(compile(rev, 2, &bad).is_err());
    }
}
