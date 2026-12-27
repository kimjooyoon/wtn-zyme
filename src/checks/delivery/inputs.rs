use super::{BTreeMap, R, Value, hash, identity, json, list, pin};

const PAID: u8 = 0;
const MATCH: u8 = 1;
const MISMATCH: u8 = 2;
const PENDING: u8 = 3;
const CHECK: u8 = 4;

pub(crate) fn route(scope: &Value, samples: &Value) -> R<Value> {
    let [exe, epoch, result, count] = list(scope)? else {
        return Err((27, 0));
    };
    let [first, second] = list(samples)? else {
        return Err((27, 0));
    };
    if ![exe, epoch, result].iter().all(|v| pin(v, 64)) {
        return Err((27, 0));
    }
    let flags = [
        super::grade::<2>(count, first)?,
        super::grade::<2>(count, second)?,
    ];
    if first[0][3] != second[0][3] || first[1][3] != second[1][3] {
        return Err((31, 0));
    }
    Ok(json!([
        67,
        2,
        u8::from(flags == [0, 0]),
        flags,
        hash(&json!([67, 2, scope, samples])),
        false
    ]))
}

fn condition(v: &Value, i: usize) -> R<&str> {
    let s = v.as_str().ok_or((27, i))?;
    let Some(("sha256" | "check", digest)) = s.split_once('-') else {
        return Err((27, i));
    };
    if digest.len() != 64
        || !digest
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
    {
        return Err((27, i));
    }
    Ok(s)
}

struct Run {
    first: Value,
    denied: Option<usize>,
}

fn series(rows: &[Value]) -> R<Option<Run>> {
    if !rows[0].is_number() {
        return Ok(None);
    }
    let [count, prefix, origin, required, prior, bits] = rows else {
        return Err((27, 0));
    };
    let n = count
        .as_u64()
        .filter(|x| (1..=256).contains(x))
        .ok_or((27, 0))? as usize;
    let name = identity(prefix, 0)?;
    if name.len() + (n - 1).to_string().len() > 500
        || !origin.is_u64()
        || !pin(bits, n.div_ceil(8) * 2)
    {
        return Err((27, 0));
    }
    let grants = hex::decode(bits.as_str().unwrap()).map_err(|_| (27, 0))?;
    let allowed = |i: usize| grants[i / 8] & (1 << (i % 8)) != 0;
    if (n..grants.len() * 8).any(allowed) {
        return Err((31, n));
    }
    let denied = (0..n).find(|&i| !allowed(i));
    Ok(Some(Run {
        first: json!([
            format!("{name}0"),
            origin,
            required,
            prior,
            denied.is_none()
        ]),
        denied,
    }))
}

pub(crate) fn review(revision: &Value, rows: &Value, evidence: &Value) -> R<Value> {
    if !pin(revision, 64) || list(rows)?.is_empty() {
        return Err((27, 0));
    }
    let seal = hash(&json!([66, 2, revision, rows]));
    let page = list(rows)?;
    let run = series(page)?;
    let entries = run
        .as_ref()
        .map_or(page, |r| std::slice::from_ref(&r.first));
    let mut orders = BTreeMap::new();
    let mut unique = BTreeMap::new();
    let mut probes = Vec::new();
    let mut slots = Vec::new();
    let mut states = Vec::new();
    for (i, row) in entries.iter().enumerate() {
        let [order, source, want, proof, grant] = list(row)? else {
            return Err((27, i));
        };
        let id = identity(order, i)?;
        let required = condition(want, i)?;
        let allowed = grant.as_bool().ok_or((27, i))?;
        if !proof.is_null() {
            condition(proof, i)?;
        }
        let binding = (source, proof, allowed);
        if orders
            .insert(id, binding)
            .is_some_and(|prior| prior != binding)
        {
            return Err((31, i));
        }
        let state = if source.is_null() {
            if allowed || !proof.is_null() {
                return Err((31, i));
            }
            PENDING
        } else {
            let offset = source.as_u64().ok_or((27, i))?;
            if want == proof {
                PAID
            } else if !allowed {
                PENDING
            } else {
                let j = *unique.entry((offset, required)).or_insert_with(|| {
                    probes.push(i);
                    probes.len() - 1
                });
                slots.push((i, j));
                CHECK
            }
        };
        states.push(state);
    }
    let blocked = states.iter().position(|&s| s == PENDING);
    if blocked.is_some() {
        probes.clear();
        for (i, _) in &slots {
            states[*i] = PENDING;
        }
    }
    if !evidence.is_null() {
        let [key, answers] = list(evidence)? else {
            return Err((27, 0));
        };
        let answers = list(answers)?;
        if probes.is_empty() || key != &seal || probes.len() != answers.len() {
            return Err((31, 0));
        }
        let mut results = Vec::with_capacity(probes.len());
        for (j, (&index, answer)) in probes.iter().zip(answers).enumerate() {
            let [row, result] = list(answer)? else {
                return Err((27, j));
            };
            if row.as_u64() != Some(index as u64) {
                return Err((31, j));
            }
            results.push(match result {
                Value::Bool(true) => MATCH,
                Value::Bool(false) => MISMATCH,
                Value::Null => PENDING,
                _ => return Err((27, j)),
            });
        }
        for (i, j) in slots {
            states[i] = results[j];
        }
        probes.clear();
    }
    let first = blocked
        .map(|i| run.as_ref().and_then(|r| r.denied).unwrap_or(i))
        .or_else(|| states.iter().position(|&state| state > MATCH));
    let labels = if run.is_some() {
        json!(states[0])
    } else {
        json!(states)
    };
    Ok(json!([
        66,
        2,
        [first.is_none(), first, false, false],
        labels,
        probes,
        seal
    ]))
}
