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

fn recovery(saved: Option<&Value>, args: &[Value]) -> R<Value> {
    let [metric, approval, opening] = args else {
        return Err((27, 0));
    };
    let rows = crate::checks::purchase::lower(args)?;
    let digest = hash(&json!(["zyme.read", 1, metric, approval, opening, rows]));
    let ticket = json!(["read", 1, metric, digest]);
    let Some(saved) = saved else {
        return Ok(ticket);
    };
    if saved != &ticket {
        return Err((31, 0));
    }
    match rows.as_slice() {
        [choice, scope, expect, frame]
            if choice[0] == 25
                && choice[1] == 25
                && scope[0] == "scope"
                && expect[0] == "expect"
                && frame[0] == "frame"
                && frame[1] == json!([3, approval[1], 3]) =>
        {
            Ok(json!(["inspect", scope, expect, frame]))
        }
        [choice, scope, retain]
            if choice[0] == 0
                && scope[0] == "scope"
                && retain[0] == "retain"
                && retain[1][0] == 62
                && retain[1][1] == 6 =>
        {
            Ok(json!(["retain", scope, retain[1]]))
        }
        _ => Err((36, 0)),
    }
}

fn transfer(saved: &Value, row: &Value) -> Option<u8> {
    let name = |v: &Value| {
        v.as_str().is_some_and(|s| {
            (1..=100).contains(&s.len()) && crate::target::name(s.as_bytes(), false)
        })
    };
    let receipt = |v: &Value| {
        v.as_str()
            .and_then(|s| s.strip_prefix("demand-"))
            .is_some_and(|s| {
                s.len() == 64
                    && s.bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            })
    };
    if saved.as_object()?.len() != 5
        || !receipt(&saved["claim"])
        || saved["phase"] != "given"
        || saved["payer"] == saved["by"]
        || !(2..=1_000_000_000).contains(&saved["amount"].as_u64()?)
        || !name(&saved["payer"])
        || !name(&saved["by"])
        || row.get("error").is_some()
        || row.get("isError").is_some()
        || !name(&row["claim"])
        || !name(&row["phase"])
        || !name(&row["payer"])
        || !name(&row["by"])
        || !row["amount"].is_u64()
    {
        return None;
    }
    let mut mask = 0;
    for (i, k) in ["claim", "phase", "payer", "by", "amount"]
        .iter()
        .enumerate()
    {
        mask |= u8::from(saved[*k] != row[*k]) << i;
    }
    Some(mask)
}

fn recover_reward(same_market: &Value, saved: &Value, observed: &Value) -> R<Value> {
    let trusted = same_market == true;
    let terms = if let Some(batch) = saved.as_array() {
        if !(1..=256).contains(&batch.len()) {
            return Err((4, 1));
        }
        let page = observed["items"].as_array().filter(|items| {
            trusted
                && observed.get("error").is_none()
                && observed.get("isError").is_none()
                && pin(&observed["revision"], &[64])
                && observed["next_index"].is_null()
                && items.len() == batch.len()
        });
        batch
            .iter()
            .enumerate()
            .map(|(i, expected)| page.and_then(|items| transfer(expected, &items[i])))
            .collect()
    } else {
        vec![if trusted {
            transfer(saved, observed)
        } else {
            None
        }]
    };
    Ok(json!({"terms":terms,"attribution":null,"retry":false,"dispatch":false}))
}

#[derive(Default)]
struct Custody {
    stop: Vec<usize>,
    review: Vec<usize>,
    hold: Vec<usize>,
}

fn custody(files: &[Value], observed: &Value) -> Option<Custody> {
    let (summary, rows) = observed.as_array()?.split_last()?;
    let n = files.len();
    let meter = &summary["intake"];
    let runs = meter["runs"].as_u64()?;
    let input = meter["input_bytes"].as_u64()?;
    let stored = meter["stored_bytes"].as_u64()?;
    let route = meter["route_bytes"].as_u64()?;
    let count = n as u64;
    if rows.len() != n
        || summary.as_object()?.len() != 3
        || summary["files"] != n
        || summary["refused"] != n
        || meter.as_object()?.len() != 7
        || meter["v"] != 1
        || meter["created"] != 0
        || meter["judged"] != n
        || !(1..=count).contains(&runs)
        || !(count..=count << 23).contains(&input)
        || stored > runs << 23
        || (n == 1 && route != 0)
        || (n > 1 && !(count..=input.min(count * 1024)).contains(&route))
    {
        return None;
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut actions = Custody::default();
    for (i, (expected, row)) in files.iter().zip(rows).enumerate() {
        let key = expected.as_str()?;
        let conflict = &row["collision"];
        if !(1..=4096).contains(&key.len())
            || !seen.insert(key)
            || row.as_object()?.len() != 5
            || row["file"] != *expected
            || row["refused"] != "name_taken"
            || !row["because"].is_string()
            || conflict.as_object()?.len() != 3
            || conflict["v"] != 1
            || conflict["source"] != "stored"
        {
            return None;
        }
        match (conflict["bytes"].as_str()?, row["next"].as_str()?) {
            ("same", "stop") if stored != 0 => actions.stop.push(i),
            ("different", "review") => actions.review.push(i),
            ("unknown", "hold") => actions.hold.push(i),
            _ => return None,
        }
    }
    if (runs == 1 && !actions.hold.is_empty())
        || (actions.stop.len() == n
            && (stored > input
                || (runs == count && stored != input)
                || (runs == 1 && stored * count != input)))
    {
        return None;
    }
    Some(actions)
}

fn recover_intake(bound: &Value, files: &Value, reply: &Value) -> R<Value> {
    let keys = array(files, 1)?;
    if !(1..=64).contains(&keys.len()) {
        return Err((4, 1));
    }
    let Custody { stop, review, hold } = (bound == true)
        .then(|| custody(keys, reply))
        .flatten()
        .unwrap_or_else(|| Custody {
            hold: (0..keys.len()).collect(),
            ..Custody::default()
        });
    Ok(
        json!({"stop":stop,"review":review,"hold":hold,"dispatch":false,"retry":false,"adoption":null}),
    )
}

pub(super) fn run(frame: Value) -> R<Value> {
    let args = array(&frame, 0)?;
    match args {
        [op, x, y] if op == "same" => {
            if x == y {
                Ok(json!(true))
            } else {
                Err((31, 0))
            }
        }
        [op, x] if op == "digest" => Ok(json!(hash(x))),
        [op, observed, bytes] if op == "trial_live" => {
            let n = number(bytes)?;
            let [limit, ceiling] = Agent::TRIAL_FRAME_BYTES;
            let status = if n == 0 || observed != &json!(Agent::trial_frames()) {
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
        [op, candidate] if op == "install" => {
            let trusted = super::install()?;
            if candidate != trusted {
                return Err((31, 0));
            }
            Ok(
                json!({"scope":"descriptor_only","sha256":hash(trusted),"launch":trusted["launch"],
                "tool":"zyme_trial","dispatch":false,"publish":false}),
            )
        }
        [op, bound, saved, observed] if op == "transfer" => recover_reward(bound, saved, observed),
        [op, bound, files, reply] if op == "custody" => recover_intake(bound, files, reply),
        [op, rest @ ..] if op == "checkpoint" => recovery(None, rest),
        [op, ticket, approval, opening]
            if op == "resume" && ticket[0] == "read" && ticket[1] == 1 =>
        {
            recovery(
                Some(ticket),
                &[ticket[2].clone(), approval.clone(), opening.clone()],
            )
        }
        [op, a, b] if op == "diff" => Ok(Value::Array(crate::author::diff(a, b)?)),
        [op, a, b, c] if op == "changes" => changes(a, b, c),
        [op, job, mode, sample] if op == "selector" => selector(job, mode, sample),
        [op, rest @ ..] if op == 62 && !rest.is_empty() => crate::checks::run(rest),
        [op, command] if op == "emit" && command[0] == 30 && command[2] == json!([]) => {
            let mut a = Agent::open(None)?;
            let mode = command.get(3).cloned().unwrap_or(json!(1));
            if *command != a.request(&json!([30, mode]))? {
                return Err((31, 0));
            }
            a.request(command)
        }
        [op, _] if op == 19 || op == 30 => Agent::open(None)?.request(&frame),
        [op, ..] if op.as_u64().is_some_and(|n| matches!(n, 64..=68 | 70)) => {
            Agent::open(None)?.request(&frame)
        }
        [op, _, _] if op == 55 || op == 57 => Agent::open(None)?.request(&frame),
        _ => Err((26, 0)),
    }
}
