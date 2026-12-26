use serde_json::{Value, json};
use wtn_zyme::{Agent, book::Book, flow::Flow};
fn spec(i: usize) -> Value {
    serde_json::from_str(
        [
            include_str!("../streams/0.json"),
            include_str!("../streams/1.json"),
            include_str!("../streams/2.json"),
            include_str!("../streams/3.json"),
        ][i],
    )
    .unwrap()
}
#[test]
fn replay_pins_inputs_and_strategy() {
    let mut a = Agent::open(None).unwrap();
    let rows = json!([
        [2, 0, 0, 15],
        [2, 1, 0, 0],
        [3, 65535, 0, 17],
        [2, 65536, 0, 1],
        [3, 0, 5, 77]
    ]);
    let info = a.request(&json!([39, spec(0)])).unwrap();
    let expected = a.request(&json!([41, spec(0), rows])).unwrap();
    assert_eq!(expected[2], json!([0, 32, 32, 0, 0, 0, 0, 1]));
    for n in 0..=5 {
        let result = a.request(&json!([40, info[1], info[2], n, rows])).unwrap();
        assert_eq!(result[5], expected[5])
    }
    let mut altered = info[2].clone();
    altered[3] = json!(255);
    assert_eq!(
        a.request(&json!([40, info[1], altered, 4, rows])),
        Err((31, 0))
    );
    let r = a.request(&json!([39, spec(1)])).unwrap();
    assert_eq!(a.request(&json!([40, r[1], r[2], 4, rows])), Err((26, 4)));
    assert_eq!(
        a.request(&json!([41, spec(0), [[4, 0, 0, 1]]])),
        Err((26, 0))
    );
    assert_eq!(a.request(&json!([41, spec(1), []])), Err((4, 0)));
    assert_eq!(a.request(&json!([41, spec(1), [[2, 0, 0]]])), Err((27, 0)));
}
#[test]
fn feedback_rolls_back_and_advances() {
    let mut a = Agent::open(None).unwrap();
    let rows = json!([[1, 4], [1, 0], [1, 2], [65536, 10], [1, 5]]);
    let ans = a.request(&json!([41, spec(2), rows])).unwrap();
    assert_eq!(
        ans,
        json!([41, [3], [1, 0, 15, 0, 0, 0, 0, 0, 0, 0, 0], 5, 4, [], 2])
    );
    let flow = Flow::compile(&spec(2)).unwrap();
    let mut book = Book::<8>::default();
    let mut generated = vec![];
    let v = flow
        .drive(&rows, |e| {
            generated.push(e);
            book.apply(e)
        })
        .unwrap();
    assert_eq!(v.last[2], 15);
    assert_eq!(
        generated,
        vec![[2, 1, 0, 4], [2, 1, 0, 6], [2, 65536, 0, 20], [2, 1, 0, 5]]
    );
    assert_eq!(
        Flow::compile(&spec(0))
            .unwrap()
            .drive(&rows, |_| unreachable!()),
        Err((26, 4))
    );
    let v = a
        .request(&json!([41, spec(3), [[5, 4], [1, 7], [14, 2]]]))
        .unwrap();
    assert_eq!(
        v,
        json!([41, [13], [12], 3, 2, [[0, null, [1]], [2, null, [12]]], 0])
    );
    let mut wide = spec(3);
    wide[4] = json!(2);
    assert_eq!(
        a.request(&json!([41, wide, [[9, 3]]])).unwrap(),
        json!([41, [6], [6], 1, 1, [], 0])
    );
}
#[test]
fn every_store_agrees() {
    let f = Flow::compile(&spec(1)).unwrap();
    let mut seed = 744823u64;
    let mut next = || {
        seed = seed.wrapping_mul(12829).wrapping_add(617);
        seed >> 32
    };
    let mut events = vec![];
    for i in 0..8192 {
        let a = next() & 65535;
        let b = next() & 65535;
        events.extend([
            [2, a, 0, 550],
            [3, a, 0, 200],
            [5, a, i, 222],
            [1, a, i, 0],
            [7, a, b, 33],
            [6, a, i, 0],
            [4, b, 0, 1],
            [0, b, 0, 0],
        ])
    }
    let check = |id| {
        let mut out = vec![];
        f.execute(id, events.iter().map(Ok), |_, _, r| {
            out.extend_from_slice(r);
            Ok(())
        })
        .unwrap();
        out
    };
    let result = check(0);
    for n in [1, 2, 3, 5] {
        assert_eq!(check(n), result)
    }
    let mut packed = Book::<0>::default();
    for i in (0..=65535).rev() {
        assert_eq!(packed.apply([2, i, 0, i + 1]).unwrap()[2], i + 1);
    }
    assert_eq!(packed.apply([0, 0, 0, 0]), Err((4, 65536)));
}
#[test]
fn tuning_is_replayable_and_isolated() {
    let mut a = Agent::open(None).unwrap();
    let rows: Vec<_> = (0..256).map(|i| [2, i * 77, 0, 10]).collect();
    let ans = a.request(&json!([43, spec(0), rows, 2])).unwrap();
    assert_eq!(ans[3], 4);
    assert_eq!(ans[4][4], json!([]));
    assert_eq!(
        ans[5],
        a.request(&json!([40, ans[1], ans[2], ans[3], rows]))
            .unwrap()
    );
    for id in [42, 43] {
        assert_eq!(
            a.request(&json!([31, [[id, spec(0), rows, 0]]])),
            Err((36, 0))
        )
    }
    let mut invalid = spec(0);
    invalid[5][3][5] = json!([48, 0]);
    assert!(Flow::compile(&invalid).is_err());
}

#[test]
fn portable_dependency_roundtrip() {
    let mut agent = Agent::open(None).unwrap();
    let mut s = spec(3);
    s[5][2] = json!([0]);
    s[5][3][5] = json!([12, 0, 2, 4]);
    let pinned = agent.request(&json!([39, s])).unwrap();
    let replay = agent
        .request(&json!([40, pinned[1], pinned[2], 0, [[17, 11], [9, 3]]]))
        .unwrap();
    assert_eq!(replay[1], json!([12]));
    let mut contaminated = pinned[2].clone();
    contaminated[6][2][0][1][5][0][0] = json!(33);
    assert!(Flow::restore(&pinned[1], &contaminated).is_err());
}
