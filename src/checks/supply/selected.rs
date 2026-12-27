use super::{R, Step, Value, evaluate, hash, json, list, mask, n, numbers, pin};
use std::slice;

fn replay(have: u64, rules: &[Step], order: impl Iterator<Item = usize>) -> Option<u64> {
    let mut known = have;
    for i in order {
        let step = rules[i];
        if step.takes & !known != 0 {
            return None;
        }
        known |= step.gives;
    }
    Some(known)
}

fn reduce(rules: &[Step], have: u64, interchangeable: u64) -> Vec<usize> {
    let mut order = Vec::with_capacity(rules.len());
    let mut supplied = 0;
    let mut sources = 0;
    for (i, step) in rules.iter().enumerate() {
        if step.gives.count_ones() > 1 && step.takes & !have == 0 {
            order.push(i);
            supplied |= step.gives;
            sources |= 1u64 << i;
        }
    }
    for (i, step) in rules.iter().enumerate() {
        if sources & (1u64 << i) != 0 {
            continue;
        }
        if step.takes & !have == 0
            && step.gives.is_power_of_two()
            && step.gives & supplied & interchangeable != 0
        {
            continue;
        }
        order.push(i);
    }
    order
}

fn stop(reason: u64) -> R<Value> {
    Ok(json!([65, 2, [0, reason, false, false], [], [], null]))
}

pub(super) fn project(args: &[Value]) -> R<Value> {
    let [revision, terms, active, scope, original, echo] = args else {
        return Err((27, 0));
    };
    let [interchangeable, unbound] = numbers(scope)?;
    let check =
        |choice: &Value, draft| evaluate(revision, terms, active, slice::from_ref(choice), draft);
    let base = check(original, true)?;
    let prior = &base[3][0];
    let invalid = n(&prior[1])? & (1 | 2 | 8);
    if invalid != 0 {
        return stop(invalid);
    }
    if list(active)?.iter().any(|row| row[1] != 1) {
        return stop(32);
    }
    let have = n(&base[2][1])?;
    let lines = list(&original[2])?;
    if unbound != mask(lines.len()) {
        return stop(64);
    }
    let rules = lines
        .iter()
        .map(|line| {
            Ok(Step {
                takes: n(&line[4])?,
                gives: n(&line[5])?,
            })
        })
        .collect::<R<Vec<_>>>()?;
    let Some(before) = replay(have, &rules, 0..lines.len()) else {
        return stop(8);
    };
    let order = reduce(&rules, have, interchangeable);
    if order.len() == lines.len() {
        return stop(128);
    }
    if replay(have, &rules, order.iter().copied()) != Some(before) {
        return stop(8);
    }
    let reduced = order.iter().map(|&i| &lines[i]).collect::<Vec<_>>();
    let draft = json!([revision, null, reduced]);
    let seal = hash(&json!([65, 2, &args[..5], order]));
    let (stage, report) = if echo.is_null() {
        (1, check(&draft, true)?)
    } else {
        let [binding, current] = list(echo)? else {
            return Err((27, 5));
        };
        if *binding != seal
            || current[0] != *revision
            || !pin(&current[1], 64)
            || current[1] == original[1]
            || current[2] != draft[2]
        {
            return stop(256);
        }
        (2, check(current, false)?)
    };
    let result = &report[3][0];
    if result[1] != 0 {
        return stop(n(&result[1])?);
    }
    if report[1][0] != 1 || n(&result[2])? >= n(&prior[2])? || n(&result[3])? > n(&prior[3])? {
        return stop(128);
    }
    Ok(json!([
        65,
        2,
        [stage, 0, false, false],
        order,
        [[prior[2], result[2]], [prior[3], result[3]]],
        if stage == 1 {
            seal
        } else {
            hash(&json!([seal, echo]))
        }
    ]))
}

#[test]
fn selected_exhausts_three_item_orders_and_permission_masks() {
    let rules = (1u64..8)
        .flat_map(|gives| {
            (0u64..8)
                .filter(move |takes| gives & takes == 0)
                .map(move |takes| Step { takes, gives })
        })
        .collect::<Vec<_>>();
    let mut valid = 0;
    let mut shorter = 0;
    for [a, b, c] in (0..rules.len().pow(3)).map(|mut i| {
        std::array::from_fn(|_| {
            let step = rules[i % rules.len()];
            i /= rules.len();
            step
        })
    }) {
        let rs = [a, b, c];
        for have in 0u64..8 {
            let Some(initial) = replay(have, &rs, 0..3) else {
                continue;
            };
            valid += 1;
            for permission in 0u64..8 {
                let order = reduce(&rs, have, permission);
                let mut seen = 0;
                let mut available = have;
                for &i in &order {
                    assert_eq!(seen & (1 << i), 0);
                    seen |= 1 << i;
                    assert_eq!(rs[i].takes & !available, 0);
                    available |= rs[i].gives;
                }
                assert_eq!(available, initial);
                for (i, step) in rs.iter().enumerate() {
                    if seen & (1 << i) == 0 {
                        assert_eq!(step.gives.count_ones(), 1);
                        assert_eq!(step.gives & !permission, 0);
                        assert_eq!(step.takes & !have, 0);
                        assert!(order.iter().any(|&j| rs[j].gives.count_ones() > 1
                            && rs[j].takes & !have == 0
                            && rs[j].gives & step.gives != 0));
                    }
                }
                shorter += usize::from(order.len() < 3);
            }
        }
    }
    assert_eq!((rules.len(), valid), (19, 29_798));
    assert!(shorter > 0);
}
