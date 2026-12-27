use super::{Agent, R, Value, array, hash, json, number};
use sha2::{Digest, Sha256};
use std::sync::OnceLock;

fn selector(job: &Value, mode: &Value, sample: &Value) -> R<Value> {
    static FACTS: OnceLock<(Value, Value, Value)> = OnceLock::new();
    let (spec, expected, probes) = FACTS.get_or_init(|| {
        (
            serde_json::from_str(include_str!(
                "../../../../proof/induction/choice/scope.json"
            ))
            .unwrap(),
            serde_json::from_str(include_str!(
                "../../../../proof/induction/choice/observed.json"
            ))
            .unwrap(),
            serde_json::from_str(include_str!(
                "../../../../proof/induction/choice/probe.json"
            ))
            .unwrap(),
        )
    });
    let row = array(&expected["rows"], 0)?
        .iter()
        .find(|r| r[1] == *mode && r[2] == *sample)
        .ok_or((36, 0))?;
    let id = number(&row[0])?;
    if job[0] != 19 || hash(&job[1]) != spec["program"][0] {
        return Err((31, 0));
    }
    let mut agent = Agent::open(None)?;
    let built = agent.request(job)?;
    let plan = agent.request(&json!([12, built[1]]))?;
    if hash(&json!([job, built, plan[1]])) != spec["program"][5] {
        return Err((31, 1));
    }
    let input = crate::session::numbers(&row[3], 8)?;
    let program = crate::compile(&crate::session::bytes(&built[1])?)?;
    if json!(program.kernel()?.apply(&input)?) != row[4] {
        return Err((31, 2));
    }
    let mut digest = Sha256::new();
    let mut routes = Vec::new();
    let mask = number(&row[7])?;
    for (i, metric) in array(&probes["metrics"], 0)?.iter().enumerate() {
        let result = crate::checks::run(&[json!(6), metric.clone(), mode.clone(), sample.clone()])?;
        let d = &result[1];
        if d[1][1] != row[9]
            || d[1][4] != spec["program"][0]
            || d[0][6] != row[8]
            || d[0][4]
                != if mask & (1 << i) != 0 {
                    mode.clone()
                } else {
                    json!(0)
                }
            || !array(&expected["sources"], 0)?.contains(&d[1][3])
        {
            return Err((31, i));
        }
        routes.push(d[0][4].clone());
        digest.update(serde_json::to_vec(&result).unwrap());
        digest.update(b"\n");
    }
    if probes["detail_sha256"][id] != hex::encode(digest.finalize()) {
        return Err((31, 3));
    }
    Ok(json!([
        "verified", mode, sample, row[4], row[5], row[6], row[7], row[8], routes, row[9]
    ]))
}

fn pin(v: &Value, sizes: &[usize]) -> bool {
    v.as_str().is_some_and(|s| {
        sizes.contains(&s.len())
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

fn changes(old: &Value, new: &Value, expected: &Value) -> R<Value> {
    let [pack, prior, before] = array(old, 0)? else {
        return Err((27, 0));
    };
    let [other, next, after] = array(new, 1)? else {
        return Err((27, 1));
    };
    if pack != other
        || !pin(pack, &[64])
        || !pin(prior, &[40, 64])
        || !pin(next, &[40, 64])
        || !before.is_object()
        || !after.is_object()
    {
        return Err((31, 0));
    }
    let deltas = array(expected, 2)?;
    if deltas.len() > 128 {
        return Err((4, 2));
    }
    let mut updated = before.clone();
    let mut paths = Vec::new();
    for (i, diff) in deltas.iter().enumerate() {
        let [path, was, now] = array(diff, i)? else {
            return Err((27, i));
        };
        let fields = array(path, i)?;
        if fields.is_empty()
            || fields.len() > 16
            || was == now
            || was.is_object()
            || now.is_object()
            || was.is_array()
            || now.is_array()
        {
            return Err((27, i));
        }
        let mut value = &mut updated;
        let mut original = before;
        for field in fields {
            (value, original) = if let Some(key) = field.as_str() {
                (
                    value.get_mut(key).ok_or((25, i))?,
                    original.get(key).ok_or((25, i))?,
                )
            } else {
                let k = number(field)?;
                (
                    value.get_mut(k).ok_or((25, i))?,
                    original.get(k).ok_or((25, i))?,
                )
            }
        }
        if value != was || original != was {
            return Err((31, i));
        }
        *value = now.clone();
        paths.push(path);
    }
    if updated != *after {
        return Err((31, deltas.len()));
    }
    Ok(json!(["matched", pack, prior, next, paths]))
}

include!("ops/custody.rs");
pub(super) mod reuse;
pub(super) fn run(frame: &[&Value]) -> R<Value> {
    let (&op, args) = frame.split_first().ok_or((26, 0))?;
    let owned = |v: &[&Value]| v.iter().map(|x| (*x).clone()).collect::<Vec<_>>();
    let dispatch = || Agent::open(None)?.request(&Value::Array(owned(frame)));
    match args {
        [scope, ids, terms, pages] if op == "fit_reuse" => {
            reuse::fit(scope, ids, terms, pages).map(reuse::compact)
        }
        [scope, ids, terms, pages, preview] if op == "check_reuse" => {
            reuse::review(&reuse::fit(scope, ids, terms, pages)?, preview)
        }
        [x, y] if op == "same" => {
            if x == y {
                Ok(json!(true))
            } else {
                Err((31, 0))
            }
        }
        [x] if op == "digest" => Ok(json!(hash(x))),
        [observed, bytes] if op == "trial_live" => {
            let n = number(bytes)?;
            let [limit, ceiling] = Agent::TRIAL_FRAME_BYTES;
            let status = if n == 0 || *observed != &json!(Agent::trial_frames()) {
                "unknown"
            } else if n <= limit {
                "fits"
            } else if n <= ceiling {
                "reject"
            } else {
                "close"
            };
            Ok(json!({"status":status,"hold":status!="fits","dispatch":false,"retry":false}))
        }
        [candidate] if op == "install" => {
            let trusted = super::install()?;
            if *candidate != trusted {
                return Err((31, 0));
            }
            Ok(
                json!({"scope":"descriptor_only","sha256":hash(trusted),"launch":trusted["launch"],
                "tool":"zyme_trial","dispatch":false,"publish":false}),
            )
        }
        [bound, saved, observed] if op == "transfer" => recover_reward(bound, saved, observed),
        [bound, files, reply] if op == "custody" => recover_intake(bound, files, reply),
        rest if let Some(name) = op.as_str()
            && crate::recovery::STEPS.iter().any(|s| s.name == name) =>
        {
            crate::recovery::run(name, rest)
        }
        rest if let Some(step) = crate::grants::STEPS.iter().find(|s| op == s.name) => {
            crate::grants::run(step, rest)
        }
        rest if let Some(answer) = crate::tranche::execute(op, rest) => answer,
        rest if op == "checkpoint" => recovery(None, &owned(rest)),
        [ticket, approval, opening] if op == "resume" && ticket[0] == "read" && ticket[1] == 1 => {
            recovery(
                Some(ticket),
                &[ticket[2].clone(), (*approval).clone(), (*opening).clone()],
            )
        }
        [a, b] if op == "diff" => Ok(Value::Array(crate::author::diff(a, b)?)),
        [a, b, c] if op == "changes" => changes(a, b, c),
        [job, mode, sample] if op == "selector" => selector(job, mode, sample),
        rest if op == 62 && !rest.is_empty() => crate::checks::run(&owned(rest)),
        [command] if op == "emit" && command[0] == 30 && command[2] == json!([]) => {
            let mut a = Agent::open(None)?;
            let mode = command.get(3).cloned().unwrap_or(json!(1));
            if **command != a.request(&json!([30, mode]))? {
                return Err((31, 0));
            }
            a.request(command)
        }
        [_] if op == 19 || op == 30 => dispatch(),
        [..] if op.as_u64().is_some_and(|n| matches!(n, 64..=68 | 70)) => dispatch(),
        [_, _] if op == 55 || op == 57 => dispatch(),
        [mode, _, _] if op == 55 && (**mode == 3 || **mode == 4) => dispatch(),
        _ => Err((26, 0)),
    }
}
