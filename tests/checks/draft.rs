#[test]
fn claim_draft_binds_external_approval_and_amounts_without_dispatch() {
    let mut a = Agent::open(None).unwrap();
    for id in 693..=695 {
        let page = a.tool(&json!({"call":"find","args":["show",id],"remaining":8192}));
        assert_eq!(page["data"][0][0], id, "{page}");
        assert_eq!(page["data"][1]["dispatch"], false, "{page}");
        assert_eq!(page["data"][1]["retry"], false, "{page}");
        assert!(page["next"].is_null(), "{page}");
    }
    let rev = "ad".repeat(32);
    let pairs = [[8, 8], [11, 28], [19, 32]];
    let plan = drive(&mut a, json!([64, 82, rev, 7, pairs]));
    let task = drive(&mut a, json!([63, ["run", "claim_plan", [rev, 7, pairs]]]));
    assert_eq!(task[1]["data"][0], plan, "{task}");
    let tag = &plan[2][3];
    let grant = [257, 7, 7, 8, 19, 0, 0, 68, 32, 3];
    assert_eq!(plan[5], json!(grant));
    let req = json!([63,["scoped","claim_prepare",[{"2":[task[1]["ref"],0]},tag,grant],[[0,[task[1]["ref"],0]]]]]);
    let response = drive(&mut a, req);
    let built = drive(&mut a, json!([64, 80, rev, plan[3], plan[4]]));
    assert_eq!(
        response[1]["data"],
        json!([built, true, true]),
        "{response}"
    );
    let review = json!([64, 83, plan, tag, grant]);
    assert_eq!(drive(&mut a, review.clone())[4], 0);
    for at in [
        "/2/0",
        "/2/1",
        "/2/2/0",
        "/2/2/1",
        "/2/2/2",
        "/2/2/3",
        "/2/3/3/2/3",
        "/2/4/2/0/0",
        "/2/5/2",
        "/3",
        "/4",
        "/4/7",
    ] {
        let mut changed = review.clone();
        *changed.pointer_mut(at).unwrap() = json!(1);
        assert!(a.request(&changed).is_err(), "{at}");
    }
    let mut changed = review;
    changed[2].as_array_mut().unwrap().push(Value::Null);
    assert!(a.request(&changed).is_err());
    let foreign = json!([2, 1, [[8]]]);
    let preview = drive(&mut a, json!([64, 81, rev, plan[3], foreign]));
    let bad = json!([64, 82, preview[1], plan[3], foreign, preview[3]]);
    assert!(
        a.request(&json!([64, 83, bad, preview[1][3], preview[3]]))
            .is_err()
    );
    for bad in [
        json!([]),
        json!([[2, 8], [2, 12]]),
        json!([[0, 10]]),
        json!([[0, 0]]),
        json!([[0, 4_000_000_004u64]]),
        json!([[65536, 8]]),
        json!([[1, 12, 0]]),
        json!([[1.0, 8]]),
    ] {
        assert!(a.request(&json!([64, 82, rev, 7, bad])).is_err(), "{bad}");
    }
}

#[test]
fn claim_synthesis_covers_dense_irregular_and_unencodable_without_truncation() {
    use wtn_zyme::book::{draft::synthesize, program::Program};
    let pin = [33; 32];
    let rev = json!(hex::encode(pin));
    let replay = |terms: &[(u16, u32)]| {
        let draft = synthesize(&rev, 65535, terms).unwrap();
        let mut agent = Agent::open(None).unwrap();
        let result = drive(&mut agent, json!([64, 80, rev, draft[3], draft[4]]));
        let tag = hex::decode(draft[2][3].as_str().unwrap())
            .unwrap()
            .try_into()
            .unwrap();
        let bytes = result[3].as_str().unwrap().as_bytes();
        let program = Program::open_claims(&pin, &tag, bytes).unwrap();
        assert!(
            program.claims().eq(terms
                .iter()
                .map(|&(id, bond)| [8, 65535, id as u64, bond as u64]))
        );
        bytes.len()
    };
    let max: Vec<_> = (0..=65535u16).map(|i| (i, 4_000_000_000u32)).collect();
    assert!(replay(&max) < 65);
    let pattern: Vec<_> = (0..2048u16)
        .map(|i| {
            (
                i,
                8 + 4 * ((u64::from(i) * 500_000_000) % 999_999_999) as u32,
            )
        })
        .collect();
    assert!(replay(&pattern) < 90);
    let odd: Vec<_> = (0..8192u16)
        .map(|i| (i, 8 + 4 * (u32::from(i).pow(2) % 10007)))
        .collect();
    assert!(replay(&odd[..101]) > 1000);
    assert_eq!(synthesize(&rev, 2, &odd), Err((4, 0)));
}
