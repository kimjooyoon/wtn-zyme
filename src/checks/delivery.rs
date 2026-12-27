use super::{R, Value, hash, json, list, n, pin};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub(crate) mod inputs;

#[derive(Clone, Copy, PartialEq)]
enum Item {
    Body([u8; 32], bool),
    Hidden,
    Error,
}

fn identity(id: &Value, i: usize) -> R<&str> {
    id.as_str()
        .filter(|s| !s.is_empty() && s.len() <= 500 && s.bytes().all(|b| b.is_ascii_graphic()))
        .ok_or((27, i))
}

fn decode(items: &[Value], i: usize, id: &Value, decoded: &[Item], bytes: &mut usize) -> R<Item> {
    let item = &items[i];
    Ok(match item {
        Value::String(text) => {
            *bytes = bytes
                .checked_add(text.len())
                .filter(|n| *n <= 1 << 20)
                .ok_or((4, i))?;
            Item::Body(
                Sha256::digest(text.as_bytes()).into(),
                text.starts_with("wtn-z1:"),
            )
        }
        Value::Number(_) => {
            let j = usize::try_from(n(item)?).map_err(|_| (27, i))?;
            if j >= i || !items[j].is_string() {
                return Err((31, i));
            }
            decoded[j]
        }
        Value::Object(obj)
            if item["withheld"] == "not_paid"
                && pin(&item["sha256"], 64)
                && item["bytes"].is_u64()
                && obj
                    .keys()
                    .all(|k| matches!(k.as_str(), "withheld" | "sha256" | "bytes" | "proof")) =>
        {
            Item::Hidden
        }
        Value::Object(obj) if obj.len() == 2 && item["id"] == *id && item["error"].is_string() => {
            Item::Error
        }
        _ => return Err((27, i)),
    })
}

pub(crate) fn check(request: &Value, page: &Value) -> R<Value> {
    let expected = list(request)?;
    let items = list(&page["items"])?;
    let count = items.len();
    if count == 0 || count > expected.len() || page.get("revision").is_some() {
        return Err((27, 0));
    }
    let next = &page["next_index"];
    if (count == expected.len() && !next.is_null())
        || (count < expected.len() && next.as_u64() != Some(count as u64))
    {
        return Err((31, count));
    }
    let mut seal = Sha256::new();
    seal.update(b"zyme.delivery.1");
    seal.update((expected.len() as u16).to_le_bytes());
    let mut seen = BTreeMap::new();
    let mut decoded = Vec::with_capacity(count);
    let mut states = Vec::with_capacity(count);
    let mut bytes = 0usize;
    for (i, row) in expected.iter().enumerate() {
        let [id, want] = list(row)? else {
            return Err((27, i));
        };
        let name = identity(id, i)?;
        if !want.is_null() && !pin(want, 64) {
            return Err((27, i));
        }
        seal.update((name.len() as u16).to_le_bytes());
        seal.update(name.as_bytes());
        seal.update([u8::from(!want.is_null())]);
        if let Some(value) = want.as_str() {
            seal.update(value.as_bytes());
        }
        if i >= count {
            continue;
        }
        let value = decode(items, i, id, &decoded, &mut bytes)?;
        if seen.insert(name, value).is_some_and(|prior| prior != value) {
            return Err((31, i));
        }
        let status = match value {
            Item::Body(digest, encoded) => {
                if encoded {
                    5
                } else if want.is_null() {
                    1
                } else {
                    let mut target = [0u8; 32];
                    hex::decode_to_slice(want.as_str().unwrap(), &mut target)
                        .map_err(|_| (27, i))?;
                    if target == digest { 0 } else { 2 }
                }
            }
            Item::Hidden => 3,
            Item::Error => 4,
        };
        seal.update([status]);
        if let Item::Body(digest, _) = value {
            seal.update(digest);
        }
        decoded.push(value);
        states.push(status);
    }
    seal.update((count as u16).to_le_bytes());
    let matched = next.is_null() && states.iter().all(|&x| x == 0);
    Ok(json!([
        66,
        [matched, next, false],
        states,
        hex::encode(seal.finalize())
    ]))
}

pub(crate) fn job() -> Value {
    gate(false)
}

fn gate(shared: bool) -> Value {
    let mut ops = (0..8).map(|i| json!([10, i])).collect::<Vec<_>>();
    ops.extend([json!([1, 97]), json!([1, 103]), json!([1, 100])]);
    let mut prev = None;
    for (i, limit) in [8, 9, 9, if shared { 10 } else { 8 }]
        .into_iter()
        .enumerate()
    {
        let at = ops.len();
        ops.extend([
            json!([34, i, limit]),
            json!([34, i + 4, 10]),
            json!([35, at, at + 1]),
        ]);
        if let Some(x) = prev {
            ops.push(json!([41, x, at + 2]));
        }
        prev = Some(ops.len() - 1);
    }
    let i = ops.len();
    ops.extend([json!([1, 1]), json!([45, i - 1, i]), json!([48, i + 1])]);
    json!([1, 0, [], ops])
}

fn grade<const N: usize>(size: &Value, observations: &Value) -> R<u8> {
    let size = n(size)?;
    if !(1..=256).contains(&size) {
        return Err((27, 0));
    }
    Ok(compare::<N>(observations)? | (u8::from(size == 1) << 3))
}

pub(super) fn compare<const N: usize>(observations: &Value) -> R<u8> {
    compare_mode::<N>(observations, false)
}

pub(crate) fn shared(observations: &Value) -> R<u8> {
    compare_mode::<2>(observations, true)
}

fn compare_mode<const N: usize>(observations: &Value, shared: bool) -> R<u8> {
    static PLAN: [std::sync::OnceLock<R<crate::Plan>>; 2] =
        [const { std::sync::OnceLock::new() }; 2];
    let rows = list(observations)?;
    if rows.len() != N {
        return Err((27, 0));
    }
    let mut metrics = [[0; 4]; N];
    for (i, row) in rows.iter().enumerate() {
        let [p50, p95, rss, bytes] = list(row)? else {
            return Err((27, i));
        };
        let values = [n(p50)?, n(p95)?, n(rss)?, n(bytes)?];
        if values.contains(&0)
            || values[1] < values[0]
            || values.iter().any(|&x| x > u64::MAX / 103)
        {
            return Err((27, i));
        }
        metrics[i] = values;
    }
    if metrics[..if shared { N } else { N - 1 }]
        .iter()
        .any(|row| row[3] != metrics[0][3])
    {
        return Err((31, 0));
    }
    let plan = PLAN[usize::from(shared)]
        .get_or_init(|| Ok(crate::library::Bank::default().product(&gate(shared))?.plan))
        .as_ref()
        .map_err(|e| *e)?;
    let mut kernel = plan.kernel()?;
    let mut bits = 0;
    let mut input = [0; 8];
    input[4..].copy_from_slice(&metrics[N - 1]);
    for (i, row) in metrics[..N - 1].iter().enumerate() {
        input[..4].copy_from_slice(row);
        if kernel.apply(&input)? != [1] {
            bits |= 1 << i;
        }
    }
    Ok(bits)
}

pub(crate) fn route(size: &Value, observations: &Value) -> R<Value> {
    let bits = grade::<4>(size, observations)?;
    Ok(json!([67, if bits == 0 { 3 } else { 1 }, bits, false]))
}

pub(crate) fn profile(data: &Value) -> R<Value> {
    let [scope, sample, holdout] = list(data)? else {
        return Err((27, 0));
    };
    let [exe, role, modern, count, width, repeat] = list(scope)? else {
        return Err((27, 0));
    };
    if !pin(exe, 64)
        || !matches!(role.as_str(), Some("--buyer" | "--ledger-buyer"))
        || !modern.is_boolean()
        || !repeat.is_boolean()
        || !(1..=1 << 20).contains(&n(width)?)
        || (count == 1 && repeat == true)
    {
        return Err((27, 0));
    }
    let first = route(count, sample)?;
    let second = route(count, holdout)?;
    if list(sample)?
        .iter()
        .zip(list(holdout)?)
        .any(|(a, b)| a[3] != b[3])
    {
        return Err((31, 0));
    }
    let selected = if first[1] == 3 && second[1] == 3 {
        3
    } else {
        1
    };
    Ok(json!([
        68,
        hash(&json!([68, 1, data])),
        selected,
        [first[2], second[2]],
        false
    ]))
}

fn records() -> &'static Value {
    static STORE: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    STORE.get_or_init(|| serde_json::from_str(include_str!("reads.json")).unwrap())
}

fn indexed(key: &Value) -> R<(&'static Value, Value)> {
    let doc = records();
    let item = list(&doc["profiles"])?
        .iter()
        .find(|r| r["pin"] == *key)
        .ok_or((36, 0))?;
    let data = &item["profile"];
    let decision = profile(data)?;
    let scope = list(&data[0])?;
    let row = measured(&scope[1..])?;
    if !promoted(row)?
        || decision[1] != *key
        || decision[2] != row[1]
        || decision[3] != row[2]
        || scope[0] != doc["binary"][1]
    {
        return Err((31, 0));
    }
    Ok((data, decision))
}

fn measured(scope: &[Value]) -> R<&'static Value> {
    list(&records()["executed"])?
        .iter()
        .find(|r| r[0].as_array().is_some_and(|s| s == scope))
        .ok_or((36, 0))
}

fn promoted(row: &Value) -> R<bool> {
    let times = &row[4];
    let fits = |column: usize, threshold: u128| -> R<bool> {
        let base = n(&times[0][column])? as u128;
        let trial = n(&times[1][column])? as u128;
        Ok(base > 0 && trial > 0 && trial * 100 <= base * threshold)
    };
    let faster = fits(0, 97)? && fits(1, 103)?;
    if row[5] != faster {
        return Err((31, 0));
    }
    Ok(row[1] == 3 && faster)
}

pub(crate) fn lookup(query: &Value) -> R<Value> {
    let scope = list(query)?;
    let doc = records();
    if scope.is_empty() {
        return Ok(json!([
            70,
            doc["source"],
            doc["artifact"],
            doc["host"][1],
            doc["binary"][1],
            list(&doc["executed"])?.len(),
            list(&doc["profiles"])?.len()
        ]));
    }
    let [role, modern, _, _, _] = scope else {
        return Err((27, 0));
    };
    let row = measured(scope)?;
    let host = if promoted(row)? {
        let item = list(&doc["profiles"])?
            .iter()
            .find(|item| item["profile"][0].as_array().and_then(|v| v.get(1..)) == Some(scope))
            .ok_or((31, 0))?;
        let (data, decision) = indexed(&item["pin"])?;
        if list(&data[0])?.get(1..) != Some(scope) {
            return Err((31, 0));
        }
        json!([data[0][0], role, modern, decision[1], 0])
    } else {
        Value::Null
    };
    Ok(json!([
        70,
        doc["source"][1],
        scope,
        row[1],
        row[3],
        row[4],
        host
    ]))
}

include!("delivery/stream.rs");
