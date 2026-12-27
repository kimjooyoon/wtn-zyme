use super::{R, Value, hash, json, list, n, route};
use crate::checks::delivery;

fn replay(pair: &Value, mode: u64) -> R<(&Value, &Value)> {
    let [req, result] = list(pair)? else {
        return Err((27, 3));
    };
    let [op, kind, scope, rows] = list(req)? else {
        return Err((27, 3));
    };
    if *op != 67 || *kind != 4 || scope[0][1] != mode || route(scope, rows)? != *result {
        return Err((31, 3));
    }
    Ok((req, result))
}

pub(crate) fn prefer(mask: &Value, observations: &Value) -> R<Value> {
    let allowed = n(mask)?;
    if allowed > 3 {
        return Err((27, 2));
    }
    Ok(compile(observations)?.select(allowed))
}

pub(super) struct Policy<'a> {
    pub(super) flags: [[u8; 2]; 2],
    pub(super) delta: [u8; 2],
    pub(super) scope: &'a Value,
    pub(super) results: [&'a Value; 2],
}

pub(super) fn compile(observations: &Value) -> R<Policy<'_>> {
    let [split, session] = list(observations)? else {
        return Err((27, 3));
    };
    let (q, a) = replay(split, 91)?;
    let (r, b) = replay(session, 95)?;
    let left = list(&q[2])?;
    let right = list(&r[2])?;
    if left[1..6] != right[1..6] || left[0][2] != right[0][2] || a[4] == b[4] {
        return Err((31, 4));
    }
    for i in 0..2 {
        for j in 0..2 {
            if q[3][i] == r[3][j] {
                return Err((31, 5));
            }
        }
    }
    let mut flags = [[0u8; 2]; 2];
    let mut delta = [0u8; 2];
    for (i, d) in delta.iter_mut().enumerate() {
        let x = &a[5][i];
        let y = &b[5][i];
        for (k, candidate) in [&x[1], &y[1]].into_iter().enumerate() {
            flags[k][i] = delivery::compare::<3>(&json!([x[0], y[0], candidate]))?;
        }
        *d = delivery::shared(&json!([x[1], y[1]]))?;
    }
    Ok(Policy {
        flags,
        delta,
        scope: &q[2],
        results: [a, b],
    })
}

impl Policy<'_> {
    pub(super) fn select(&self, allowed: u64) -> Value {
        let Self {
            flags,
            delta,
            results: [a, b],
            ..
        } = *self;
        let fresh = allowed & 1 != 0 && flags[0] == [0, 0];
        let retained = allowed & 2 != 0 && flags[1] == [0, 0];
        let pick = if retained && (!fresh || delta == [0, 0]) {
            727
        } else if fresh {
            717
        } else {
            0
        };
        let seal = hash(&json!([67, 5, allowed, a[4], b[4]]));
        json!([67, 5, pick, allowed, flags, delta, seal, false])
    }
}
