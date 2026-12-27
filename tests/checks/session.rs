#[test]
fn claim_session_seals_only_the_exact_approved_authority() {
    let mut a = Agent::open(None).unwrap();
    for id in 726..=728 {
        let page = a.tool(&json!({"call":"find","args":["show",id],"remaining":8192,"tokens":384}));
        assert_eq!(page["data"][0][0], id, "{page}");
        assert!(page["next"].is_null());
        for k in ["dispatch", "retry"] {
            assert_eq!(page["data"][1][k], false);
        }
    }
    let rev = "3a".repeat(32);
    let policy = [7, 2, 0, 9, 50, 40, 3];
    let draft = drive(
        &mut a,
        json!([64, 90, rev, policy, 50, [[8, 8, 1], [4, 20, 0], [1, 32, 0]]]),
    );
    let tag = &draft[2][3];
    let grant = &draft[3][2];
    let request = json!([64, 95, draft, tag, grant]);
    let receipt = drive(&mut a, request.clone());
    let ack = receipt[3].as_str().unwrap();
    assert_eq!(ack, format!("{}\n", json!([92, tag, grant])));
    assert!(ack.len() <= 192);
    assert_eq!(receipt[2], json!([2, 28, 1, 24, 35]));
    let tool = drive(
        &mut a,
        json!([63, ["run", "claim_seal", [draft, tag, grant]]]),
    );
    assert_eq!(tool[1]["data"], json!([receipt[2], ack]), "{tool}");
    let ceil = json!([259, 7, 7, 0, 9, 0, 0, 50, 40, 3]);
    for invalid in [
        ceil.clone(),
        json!([3, 7, 7, 0, 9, 0, 0, 28, 20, 2]),
        Value::Null,
    ] {
        assert!(a.request(&json!([64, 95, draft, tag, invalid])).is_err());
    }
    assert!(a.request(&json!([64, 95, draft, rev, grant])).is_err());
    let out = json!([[64, "13".repeat(32)], [200, "14".repeat(32)]]);
    let exe = json!([[100, "11".repeat(32)], [97, "12".repeat(32)]]);
    let mut rows = Vec::new();
    let mut wtn = Vec::new();
    let mut session = Vec::new();
    for i in 0..2 {
        let mut left = vec![vec![20, 60 + i, 20]; 20];
        left.extend(vec![vec![50, 90, 45]; 5]);
        let mut right = vec![vec![20, 60 + i]; 20];
        right.extend(vec![vec![78]; 5]);
        wtn.push(left);
        session.push(right);
        rows.push(json!([
            [vec![100 + i; 20], vec![90; 5]],
            [vec![80 + i; 20], vec![78; 5]]
        ]));
    }
    let route = json!([
        67,
        4,
        [
            request,
            grant,
            tag,
            exe,
            [40, rev],
            [out, out],
            [96, wtn, session, ceil]
        ],
        rows
    ]);
    assert_eq!(drive(&mut a, route.clone())[2], 1);
    for (j, edit) in [
        (19, json!([80])),
        (20, json!([78, 78])),
        (24, json!([77])),
        (0, json!([0, 80])),
        (1, json!([1, u64::MAX])),
    ] {
        let mut bad = route.clone();
        bad[2][6][2][0][j] = edit;
        assert!(a.request(&bad).is_err());
    }
    let mut other = route.clone();
    other[2][6][3][7] = json!(51);
    assert!(a.request(&other).is_err());
    let mut false_mode = route.clone();
    false_mode[2][6][0] = json!(90);
    assert!(a.request(&false_mode).is_err());
    let mut missed = route;
    missed[2].as_array_mut().unwrap().pop();
    assert!(a.request(&missed).is_err());
}

#[test]
fn session_revision_is_checked_through_the_last_byte() {
    use sha2::{Digest, Sha256};
    use wtn_zyme::book::market::unchanged;
    let mut bytes = vec![0u8; 65537];
    let pin = Sha256::digest(&bytes).into();
    unchanged(&bytes[..], &pin).unwrap();
    for i in [0, 16383, 32768, 65536] {
        bytes[i] = 1;
        assert_eq!(unchanged(&bytes[..], &pin), Err((19, 0)));
        bytes[i] = 0;
    }
    assert_eq!(unchanged(&bytes[..65536], &pin), Err((19, 0)));
    struct Broken;
    impl std::io::Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("test"))
        }
    }
    assert_eq!(unchanged(Broken, &pin), Err((10, 0)));
}
