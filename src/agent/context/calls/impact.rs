use super::{
    R, Value, array,
    capabilities::{self, Graph, Kind, Relation},
    json,
};
use crate::library::hash;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::OnceLock,
};

fn spec() -> &'static Value {
    static SPEC: OnceLock<Value> = OnceLock::new();
    SPEC.get_or_init(|| serde_json::from_str(include_str!("claims.json")).unwrap())
}

fn table(name: &str) -> &'static [Value] {
    spec()[name].as_array().unwrap()
}

fn id(row: &Value) -> u16 {
    row[0].as_u64().unwrap().try_into().unwrap()
}

fn key(row: &'static Value, k: usize) -> &'static str {
    row[k].as_str().unwrap()
}

pub(super) fn is_consumer(path: &str) -> bool {
    table("consumers").iter().any(|c| key(c, 3) == path)
}

pub(super) fn attach(g: &mut Graph) -> R<()> {
    for b in table("bindings") {
        let name = key(b, 1);
        g.add(
            id(b),
            name,
            Kind::Contract,
            "comparison scope metric evidence",
        )?;
        for f in array(&b[2], 2)? {
            g.link(f.as_str().unwrap(), Relation::MeasuredBy, name)?;
        }
        g.link(name, Relation::CheckedBy, key(b, 8))?;
    }
    for c in table("consumers") {
        let name = key(c, 3);
        g.add(id(c), name, Kind::Consumer, key(c, 4))?;
        if let Some(capture) = crate::blood_live::capture(name).filter(|item| item.runner == name) {
            g.link(capture.source, Relation::ConsumedBy, name)?;
            g.link(name, Relation::CheckedBy, capture.spec)?;
        }
        g.link(key(c, 1), Relation::ConsumedBy, name)?;
    }
    for link in table("links") {
        let b = table("bindings")
            .iter()
            .find(|b| b[0] == link[0] && b[3] == link[2])
            .ok_or((27, 0))?;
        let c = table("consumers")
            .iter()
            .find(|c| c[0] == link[1] && c[2] == link[2])
            .ok_or((27, 0))?;
        if b[5] != c[7]
            || !array(&c[8], 0)?
                .iter()
                .all(|need| b[10].as_array().is_some_and(|v| v.contains(need)))
        {
            return Err((27, 0));
        }
        g.link(key(b, 1), Relation::ComparedAt, key(c, 3))?;
    }
    Ok(())
}

fn hex_id(v: &Value, n: usize) -> bool {
    v.as_str().is_some_and(|s| {
        s.len() == n
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

fn ordered(rev: &Value, rows: &Value) -> R<Value> {
    let input = array(rows, 2)?;
    if !hex_id(rev, 40) || !(1..=4096).contains(&input.len()) {
        return Err((27, 1));
    }
    let mut counts = [0usize; 3];
    for (i, row) in input.iter().enumerate() {
        let [
            phase,
            method,
            session,
            red,
            calls,
            bytes,
            lookup,
            offsets,
            claimed,
        ] = array(row, i)?
        else {
            return Err((27, i));
        };
        let [a, b, c, d, e, f]: [u64; 6] =
            serde::Deserialize::deserialize(offsets).map_err(|_| (27, i))?;
        if !phase.as_u64().is_some_and(|x| x <= 3)
            || !method.as_u64().is_some_and(|x| x <= 4)
            || !session.is_boolean()
            || !red.is_boolean()
            || !calls.is_u64()
            || !bytes.is_u64()
            || !lookup.is_u64()
            || !(a <= b && c < d && d <= e && e <= f && (d <= b || b <= c))
        {
            return Err((27, i));
        }
        let after = b <= c;
        if claimed.as_bool() != Some(after) || (phase == 3) != after {
            return Err((31, i));
        }
        counts[if after {
            2
        } else if d == b {
            1
        } else {
            0
        }] += 1;
    }
    Ok(json!([
        189,
        "synthetic",
        rev,
        hash(rows),
        input.len(),
        counts,
        "unattributed"
    ]))
}

#[derive(Default)]
pub(in super::super) struct Index {
    source: Vec<Value>,
    values: BTreeMap<(u16, u64), Vec<Value>>,
    uses: BTreeMap<u16, u64>,
    links: BTreeMap<(u16, u16), Value>,
}

fn pair(slot: &Value, v: &Value) -> R<Value> {
    let row = array(v, 0)?;
    let [a, b, ..] = row else { return Err((27, 0)) };
    let exact = slot[2] == true;
    if !a.is_u64()
        || !b.is_u64()
        || !(row.len() == 2 || (!exact && row.len() == 3 && row[2].is_u64()))
    {
        return Err((27, 0));
    }
    let error = if exact { Some(0) } else { v[2].as_u64() };
    let status = match error {
        None => "observed",
        Some(bp) if bp > spec()["limit_bp"].as_u64().unwrap() => "uncertain",
        Some(_) if a == b => "same",
        Some(_) if a.as_u64() > b.as_u64() => "lower",
        _ => "higher",
    };
    Ok(json!([slot[0], a, b, error, status]))
}

fn reports() -> BTreeSet<u64> {
    table("bindings")
        .iter()
        .map(|b| &b[3])
        .chain(table("consumers").iter().map(|c| &c[2]))
        .map(|v| v.as_u64().unwrap())
        .collect()
}

include!("impact/projection.rs");
fn uses(idx: Option<&Index>, c: &Value) -> Value {
    let n = idx.and_then(|ix| ix.uses.get(&id(c)));
    let state = match n {
        None => "declared",
        Some(0) => "empty",
        Some(_) => "observed",
    };
    json!([c[0], c[4], state, n, c[6]])
}

fn next(idx: Option<&Index>, scope: Option<u16>) -> R<Vec<Value>> {
    let mut out = vec![];
    for c in table("consumers") {
        for b in table("bindings") {
            if b[5] != c[7] || scope.is_some_and(|s| s != id(c) && s != id(b)) {
                continue;
            }
            let available = array(&b[10], 0)?;
            let missing: Vec<_> = array(&c[8], 0)?
                .iter()
                .filter(|v| !available.contains(v))
                .collect();
            let action = if idx.is_some_and(|ix| ix.links.contains_key(&(id(b), id(c))))
                && missing.is_empty()
            {
                "replayed"
            } else if missing.is_empty() {
                "verify_equivalence"
            } else {
                "blocked"
            };
            let seen = idx
                .and_then(|ix| ix.uses.get(&id(c)))
                .is_some_and(|v| *v > 0);
            out.push((
                !seen,
                missing.len(),
                json!([b[0], c[0], action, missing, uses(idx, c)[2]]),
            ));
        }
    }
    out.sort_by_key(|(no_receipt, gaps, _)| (*no_receipt, *gaps));
    Ok(out.into_iter().map(|(_, _, row)| row).collect())
}

pub(super) fn query(idx: Option<&Index>, args: &[Value]) -> R<Vec<Value>> {
    if args.is_empty() || matches!(args,[v] if v=="next") {
        return next(idx, None);
    }
    if matches!(args,[v] if v=="source") {
        return Ok(idx.map_or_else(|| vec![json!("no_receipt")], |ix| ix.source.clone()));
    }
    if args.len() > 3 {
        return Err((27, 0));
    }
    let Some((k, name)) = capabilities::exact(&args[0])? else {
        return Ok(vec![json!([0, "unknown"])]);
    };
    if k == 189 {
        return match args {
            [_] => Ok(vec![
                json!([189, "synthetic", "revision", "rows"]),
                spec()["offset_columns"].clone(),
                json!(["before", "at_end", "after"]),
            ]),
            [_, rev, rows] => Ok(vec![ordered(rev, rows)?]),
            _ => Err((27, 0)),
        };
    }
    if let Some(b) = table("bindings").iter().find(|v| id(v) == k) {
        if args.len() == 1 {
            let scales = idx
                .map(|ix| {
                    ix.values
                        .range((k, 0)..=(k, u64::MAX))
                        .map(|((_, n), _)| *n)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let mut result = vec![
                json!([k, name, b[3], b[9], b[5], b[6]]),
                json!([b[7], b[8]]),
                json!(scales),
            ];
            result.extend(next(idx, Some(k))?);
            if let Some(ix) = idx {
                result.extend(
                    ix.links
                        .range((k, 0)..=(k, u16::MAX))
                        .map(|(_, v)| v.clone()),
                )
            }
            return Ok(result);
        }
        let n = args[1].as_u64().filter(|n| *n > 0).ok_or((27, 1))?;
        if args.len() == 3 && !table("slots").iter().any(|s| s[0] == args[2]) {
            return Err((27, 2));
        }
        let row = idx.and_then(|ix| ix.values.get(&(k, n)));
        if let Some(row) = row {
            if args.len() == 2 {
                return Ok(row.clone());
            }
            if let Some(metric) = row.iter().find(|r| r[0] == args[2]) {
                return Ok(vec![metric.clone()]);
            }
        }
        return Ok(vec![json!([k, n, "unmeasured"])]);
    }
    if args.len() != 1 {
        return Err((27, 0));
    }
    if let Some(c) = table("consumers").iter().find(|v| id(v) == k) {
        let mut result = vec![uses(idx, c), json!([c[3], c[1], c[2], c[5], c[8]])];
        result.extend(next(idx, Some(k))?);
        return Ok(result);
    }
    let mut out = vec![];
    let mut declared = false;
    for b in table("bindings") {
        if array(&b[2], 2)?.iter().any(|s| s == name) {
            let samples = idx.is_some_and(|ix| {
                ix.values
                    .range((id(b), 0)..=(id(b), u64::MAX))
                    .next()
                    .is_some()
            });
            let linked = table("links").iter().any(|link| link[0] == b[0]);
            declared |= linked;
            let replayed = idx.is_some_and(|ix| {
                ix.links
                    .range((id(b), 0)..=(id(b), u16::MAX))
                    .next()
                    .is_some()
            });
            out.push(json!([
                b[0],
                b[1],
                if replayed {
                    "replayed"
                } else if linked {
                    "declared"
                } else if samples {
                    "observed"
                } else {
                    "unmeasured"
                },
                b[9]
            ]))
        }
    }
    for c in table("consumers").iter().filter(|c| c[1] == name) {
        out.push(uses(idx, c));
        declared = true;
    }
    if out.is_empty() {
        out.push(json!([k, name, "unmeasured"]))
    } else if !declared {
        out.push(json!([k, "no_bound_consumer"]))
    }
    Ok(out)
}
