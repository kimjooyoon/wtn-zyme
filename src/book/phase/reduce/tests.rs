use super::*;
use crate::book::phase::{encode, seal};

fn check(state: &PhaseBook, mask: u8, spans: Value) -> [usize; 2] {
    let bytes = encode(&[27; 32], &json!(mask), &spans).unwrap();
    let plan = Plan::open(&bytes, &seal(&bytes)).unwrap();
    let answer = plan.indexed(state).unwrap();
    assert_eq!(answer, plan.projected(&state.book).unwrap());
    let [words, points] = plan.reduction();
    assert!(words + points <= plan.shape()[1]);
    [words, points]
}

#[test]
fn signed_steps_and_overlap_preserve_multiplicity() {
    let mut state = PhaseBook::default();
    assert_eq!(check(&state, 1, json!([[0, 1, 32768, 1]])), [512, 0]);
    assert_eq!(state.apply([2, 0, 0, 1_000_000]).unwrap()[0], 1);
    for n in (0..1120).chain(64414..65536) {
        if n % 7 == 0 {
            continue;
        }
        assert_eq!(state.apply([5, 0, n, 4]).unwrap()[0], 1);
        if n % 3 == 1 {
            assert_eq!(state.apply([6, 0, n, 0]).unwrap()[0], 1);
        }
    }
    for n in [0, 63, 64, 1023, 1024, 64511, 64512, 65472, 65535] {
        for step in [-17i32, -3, -1, 0, 1, 2, 19] {
            for len in [1, 2, 63, 64, 65, 127, 513, 1025] {
                if (len == 1) != (step == 0) || !(0..65536).contains(&(n + step * (len - 1))) {
                    continue;
                }
                check(
                    &state,
                    1,
                    json!([[n, step, len, 7], [n, 0, 1, 5], [64, -1, 65, 2]]),
                );
            }
        }
    }
    for mask in 1..=7 {
        let work = check(
            &state,
            mask,
            json!([
                [62, 1, 69, 3],
                [65535, -1, 1025, 4],
                [0, 65535, 2, 7],
                [65535, -65535, 2, 1],
                [0, 0, 1, 16]
            ]),
        );
        assert_eq!(work, if mask == 1 { [21, 4] } else { [0, 1099] });
    }
    assert_eq!(check(&state, 1, json!([[65535, -1, 32768, 1]])), [512, 0]);
    assert_eq!(check(&state, 1, json!([[1023, 0, 1, 32768]])), [1, 0]);
    check(&state, 1, json!(vec![[1023, 1, 64, 1]; 512]));
}

#[test]
fn failed_writes_do_not_move_any_bit() {
    let mut state = PhaseBook::default();
    for (ok, e) in [
        (0, [5, 9, 0, 20]),
        (1, [3, 9, 0, 40]),
        (1, [5, 9, 0, 20]),
        (0, [6, 0, 0, 0]),
        (0, [5, 9, 0, 20]),
        (1, [6, 9, 0, 0]),
        (0, [6, 9, 0, 0]),
        (0, [5, 9, 0, 3]),
        (1, [5, 9, 64, 20]),
        (1, [6, 9, 64, 0]),
        (1, [5, 9, 65535, 20]),
    ] {
        assert_eq!(state.apply(e).unwrap()[0], ok);
        check(&state, 1, json!([[0, 1, 65, 1], [65535, 0, 1, 9]]));
    }
    assert!(state.apply([5, 9, 65536, 100]).is_err());
    assert!(state.apply([8, 4, 65535, 8]).is_err());
    assert_eq!(state.word(0), [0, 1]);
    assert_eq!(state.word(1), [0, 1]);
    assert_eq!(state.word(1023), [1 << 63, 0]);
}

#[test]
fn reduction_cost_is_bound_to_the_exact_plan() {
    let mut a = crate::Agent::open(None).unwrap();
    let bytes = encode(&[0; 32], &json!(1), &json!([[1023, -1, 1024, 32]])).unwrap();
    let tag = hex::encode(seal(&bytes));
    let frame = hex::encode(&bytes);
    assert_eq!(
        a.request(&json!([64, 125, tag, frame])).unwrap(),
        json!([
            64,
            125,
            [1, [32768, 1024], [0, 1023], "00".repeat(32)],
            [16, 0],
            false
        ])
    );
    let mut other = bytes;
    other[3] ^= 1;
    assert_eq!(
        a.request(&json!([64, 125, tag, hex::encode(other)])),
        Err((31, 0))
    );
    for malformed in [
        json!(null),
        json!(""),
        json!(frame.to_uppercase()),
        json!(format!("{frame}00")),
    ] {
        assert!(a.request(&json!([64, 125, tag, malformed])).is_err());
    }
}
