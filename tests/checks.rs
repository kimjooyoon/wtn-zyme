use serde_json::{Value, json};
use wtn_zyme::Agent;

fn drive(a: &mut Agent, v: Value) -> Value {
    a.request(&v).unwrap()
}

#[test]
fn forecasts_require_the_same_graph_and_every_signed_change() {
    let mut a = Agent::open(None).unwrap();
    let id = |n| json!([n, 160, "a".repeat(64)]);
    let wall = id(504);
    let peak = id(505);
    let expected = json!([[wall, 100, 2, 30, 300], [peak, 100, 1, 20, 0]]);
    let row = |n, m| json!([62, 1, expected, [[peak, m], [wall, n]]]);
    assert_eq!(drive(&mut a, row(70, 120))[1], true);
    for (x, y, i, reason) in [
        (65, 118, 0, 2),
        (97, 118, 0, 1),
        (70, 1199, 1, 2),
        (95, 98, 1, 1),
    ] {
        let decision = drive(&mut a, row(x, y));
        assert_eq!(decision[1], false);
        assert_eq!(decision[3][i][1], reason);
    }
    let mut v = row(71, 119);
    v[3][0][0][2] = json!("b".repeat(64));
    let r = drive(&mut a, v);
    assert_eq!(r[1], false);
    assert_eq!(r[3][1][1], 3);
    assert_eq!(r[3][2][1], 4);
    assert!(a.request(&json!([62, 1, [], []])).is_err());
    assert!(
        a.request(&json!([62, 1, expected, [[wall, 80], [wall, 80]]]))
            .is_err()
    );
    assert!(
        a.request(&json!([62, 1, [[id(501), 0, 1, 2, 1]], []]))
            .is_err()
    );
    assert!(
        a.request(&json!([62, 1, [[id(9999), 0, 1, 2, 0]], []]))
            .is_err()
    );
    let m = u64::MAX;
    assert_eq!(
        drive(
            &mut a,
            json!([
                62,
                1,
                [[wall, m, 2, m, 300], [peak, 0, 1, m, 300]],
                [[wall, 0], [peak, m]]
            ])
        )[1],
        true
    );
}

#[test]
fn additions_removals_and_rewires_are_distinct() {
    let mut a = Agent::open(None).unwrap();
    let first = json!([[1, 2, 3]]);
    let next = json!([[1, 2, 4]]);
    assert_eq!(
        drive(&mut a, json!([62, 2, first, next])),
        json!([62, 3, first, next])
    );
    for (old, new, relation) in [
        (first.clone(), first.clone(), 0),
        (first.clone(), json!([]), 1),
        (json!([]), first, 2),
    ] {
        assert_eq!(drive(&mut a, json!([62, 2, old, new]))[1], relation);
    }
    assert_eq!(
        a.tool(&json!({"call":"checks","args":["metrics"]}))["n"],
        10
    );
    assert_eq!(
        a.tool(&json!({"call":"find","args":["phase_peak"]}))["data"][0][0],
        505
    );
}

#[test]
fn only_independent_tests_share_an_ordered_input() {
    let mut a = Agent::open(None).unwrap();
    let rev = "1".repeat(40);
    let x = "a".repeat(64);
    let y = "b".repeat(64);
    let t = json!([
        [1, 0, 2, rev, [x, y], [18, 21]],
        [2, 4, 2, rev, [x, y], [20, 21]],
        [3, 4, 2, rev, [y, x], [19]],
        [4, 4, 1, rev, [x, y], [2]]
    ]);
    let r = drive(&mut a, json!([62, 3, t]));
    assert_eq!(
        r[2],
        json!([2, rev, [x, y], [18, 20, 21], [[2, [20, 21]], [1, [18, 21]]]])
    );
    let mut changed = t.clone();
    changed[2][1] = json!(5);
    assert_eq!(drive(&mut a, json!([62, 3, changed]))[2][3], json!([19]));
    for targets in [json!([]), json!([21, 20]), json!([20, 20]), json!([22])] {
        assert!(
            a.request(&json!([62, 3, [[1, 0, 2, rev, [x], targets]]]))
                .is_err()
        )
    }
    let mut other = t.clone();
    other[1][3] = json!("c".repeat(40));
    assert_eq!(
        drive(&mut a, json!([62, 3, other]))[2][4],
        json!([[2, [20, 21]]])
    );
}
