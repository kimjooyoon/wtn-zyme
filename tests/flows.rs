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
    for n in 0..=7 {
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
    for n in [1, 2, 3, 5, 6, 7] {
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
#[test]
fn retired_claims_do_not_resurface() {
    let mut control = Book::<64>::default();
    let mut compact = Book::<64, true>::default();
    let mut apply = |event| {
        assert_eq!(
            control.apply(event).unwrap(),
            compact.apply(event).unwrap(),
            "{event:?}"
        )
    };
    for owner in 0..8 {
        apply([2, owner, 0, 999_999]);
    }
    for id in (0..4096).chain([65535, 65534, 61234]) {
        apply([5, id % 8, id, id + 2])
    }
    for id in (1..4096).rev().chain([65535, 61234, 0, 65534]) {
        apply([1, 1, id, 0]);
        apply([6, 99, id, 0]);
        apply([6, id % 8, id, 0]);
        apply([1, 0, id, 0]);
        apply([5, id % 8, id, 10]);
        apply([6, id % 8, id, 0]);
    }
    assert_eq!(control.audit(1), compact.audit(1));
    let mut a = Book::<64, true>::default();
    a.apply([2, 0, 0, 100]).unwrap();
    for id in 0..32000 {
        a.apply([5, 0, id, 10]).unwrap();
        a.apply([6, 0, id, 0]).unwrap();
    }
    assert!(a.memory() < 2048);
}
#[test]
fn packed_account_promotion() {
    let mut control = Book::<8>::default();
    let mut fast = Book::<64, true>::default();
    let mut indexed = Book::<0, true>::default();
    let mut operations = vec![];
    for who in [0, 6, 65535] {
        for op in [2, 3] {
            for amount in [
                1_000_000_000,
                1_000_000_000,
                1_000_000_000,
                1_000_000_000,
                294_967_294,
                1,
                1,
            ] {
                operations.push([op, who, 0, amount]);
            }
        }
    }
    operations.extend([
        [7, 0, 65535, 77],
        [4, 0, 0, 2],
        [2, 0, 0, 2],
        [5, 6, 4, 700],
        [4, 6, 0, 4],
        [6, 6, 4, 0],
        [7, 65535, 0, 81],
    ]);
    for action in operations {
        let expected = control.apply(action).unwrap();
        assert_eq!(fast.accepts(action), expected[0] == 1);
        assert_eq!(expected, fast.apply(action).unwrap());
        assert_eq!(expected, indexed.apply(action).unwrap());
        for i in [0, 6, 65535] {
            assert_eq!(control.balance(i), fast.balance(i));
            assert_eq!(control.balance(i), indexed.balance(i));
        }
    }
}

#[test]
fn image_checks_full_graph_and_roundtrip() {
    use sha2::{Digest, Sha256};
    for k in 0..4 {
        let f = Flow::compile(&spec(k)).unwrap();
        for id in f.strategies() {
            let bytes = f.image(id).unwrap();
            let (reloaded, variant) = Flow::load(&bytes).unwrap();
            assert_eq!(variant, id);
            assert_eq!(reloaded.image(id).unwrap(), bytes);
            let input = match k {
                0 | 1 => vec![vec![2, 0, 0, 11], vec![3, 1, 0, 44]],
                _ => vec![vec![3, 5], vec![7, 2]],
            };
            let eval = |program: &Flow| {
                let mut log = vec![];
                let outcome = program
                    .execute(id, input.iter().map(Ok), |i, e, r| {
                        log.push((i, e, r.to_vec()));
                        Ok(())
                    })
                    .unwrap();
                (outcome, log)
            };
            assert_eq!(eval(&reloaded), eval(&f));
            for i in 0..bytes.len() {
                assert!(Flow::load(&bytes[..i]).is_err());
                let mut changed = bytes.clone();
                changed[i] ^= 1;
                assert!(Flow::load(&changed).is_err());
            }
            let mut longer = bytes.clone();
            longer.push(0);
            assert!(Flow::load(&longer).is_err());
        }
    }
    let f = Flow::compile(&spec(1)).unwrap();
    for (i, x) in [
        (0, 2),
        (1, 0),
        (1, 65),
        (3, 4),
        (4, 4),
        (4, 255),
        (9, 16),
        (9, 32),
        (10, 255),
        (22, 1),
        (94, 48),
        (95, 0),
        (98, 54),
        (99, 255),
    ] {
        let mut bytes = f.image(6).unwrap();
        bytes[i] = x;
        let n = bytes.len() - 32;
        let signature = Sha256::digest(&bytes[..n]);
        bytes[n..].copy_from_slice(&signature);
        assert!(Flow::load(&bytes).is_err(), "{i} {x}");
    }
}

#[test]
fn pinned_activation_is_atomic() {
    let mut a = Agent::certified().unwrap();
    let info = a.request(&json!([39, spec(1)])).unwrap();
    let mut frame = json!([49, info[1], info[2], []]);
    let pin = a.request(&frame).unwrap();
    assert!(Agent::pinned_flow(pin[2].as_str().unwrap(), &frame).is_ok());
    frame[3] = json!(vec![json!([]); 9]);
    assert_eq!(a.request(&frame), Err((4, 3)));
    assert!(Agent::pinned_flow(pin[2].as_str().unwrap(), &frame).is_err());
    assert_eq!(a.request(&json!([25])), Ok(json!([25, 16])));
    for id in [0, 5, 8, 255] {
        assert_eq!(a.request(&json!([38, id, [[2, 0, 0, 1]]])), Err((27, 1)));
    }
}

#[test]
fn wider_pages_preserve_neighbors() {
    let mut b = Book::<64, true>::default();
    let mut oracle = Book::<64>::default();
    let mut steps = vec![];
    for who in [2, 3, 63, 64, 255, 65535] {
        steps.extend([[2, who, 0, 65535], [3, who, 0, 11]]);
    }
    steps.extend([
        [2, 2, 0, 1],
        [4, 2, 0, 2],
        [7, 3, 63, 43],
        [3, 64, 0, 65525],
    ]);
    for id in [2, 64, 65535] {
        for amount in [
            1_000_000_000,
            1_000_000_000,
            1_000_000_000,
            1_000_000_000,
            295_000_000,
        ] {
            steps.push([2, id, 0, amount]);
        }
        steps.extend([[4, id, 0, 1_000_000_000], [3, id, 0, 7]]);
    }
    for e in steps {
        assert_eq!(b.apply(e), oracle.apply(e));
        for i in [0, 1, 2, 3, 4, 62, 63, 64, 65, 255, 65534, 65535] {
            assert_eq!(b.balance(i), oracle.balance(i));
        }
    }
    let mut small = Book::<64, true>::default();
    let fixed = small.memory();
    for i in 0..64 {
        small.apply([2, i, 0, 65535]).unwrap();
    }
    assert!(small.memory() - fixed <= 288);
}
