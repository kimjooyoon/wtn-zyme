use serde_json::json;
use wtn_zyme::{Session, compile, frontier, improve};

#[test]
fn typed_intents_never_dispatch_in_eval() {
    let deposit = compile(&[2, 1, 97, 18, 64]).unwrap();
    assert_eq!(deposit.artifact()[0], 3);
    assert_eq!(
        deposit.eval(&[json!({"day":5})]).unwrap(),
        [json!([3, 64, "a", 5])]
    );
    let offer = compile(&[2, 1, 120, 2, 1, 97, 129, 65]).unwrap();
    assert_eq!(offer.eval(&[]).unwrap(), [json!([3, 65, "a", 1, "x"])]);
    let goal = include_bytes!("../fixtures/goal.z");
    assert_eq!(
        compile(goal).unwrap().eval(&[]).unwrap(),
        [json!([3, 66, "ann", 21, [130, 34]])]
    );
    assert!(
        frontier(&goal[..goal.len() - 1]).unwrap()[1]
            .as_array()
            .unwrap()
            .contains(&json!(66))
    );
    for bad in [
        &[129, 129, 64][..],
        &[2, 1, 97, 129, 65],
        &[2, 1, 10, 129, 64],
        &[2, 1, 97, 18, 3, 1, 0, 64, 66],
        &[128, 3, 2, 0, 128, 34, 52],
    ] {
        assert!(compile(bad).is_err());
    }
}

#[test]
fn search_from_observation_then_reenter() {
    let mut s = Session::default();
    s.request(&json!([0, [18, 3, 2, 0, 131, 34, 52]])).unwrap();
    let r = s.request(&json!([1,1,[{"day":23}]])).unwrap();
    assert_eq!(r, json!([1, 2, [[1, [135, 131, 34, 48]]]]));
    s.request(&json!([2, 2, 0])).unwrap();
    assert_eq!(
        s.request(&json!([1, 3, []])).unwrap(),
        json!([1, 4, [[0, 21]]])
    );
}

#[test]
fn synthesis_bounds_and_overflow() {
    for target in [0, 1, 126, 127, 128, 255, u32::MAX as u64, u64::MAX] {
        for a in [1, 2, 3, 17, 127] {
            let (src, n, trials) = improve(target, &[128 + a, 34]).unwrap();
            assert_eq!(n, target - target % (a as u64));
            assert!(trials <= 65);
            assert_eq!(compile(&src).unwrap().eval(&[]).unwrap(), [json!([0, n])]);
        }
    }
    assert_eq!(improve(1, &[130, 32]), Err((17, 0)));
    assert_eq!(improve(1, &[18]), Err((16, 0)));
    assert_eq!(improve(1, &[129, 32].repeat(33)), Err((16, 0)));
}
