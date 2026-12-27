use crate::{R, library::hash};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::OnceLock,
};

pub mod bundle;
pub mod cache;
pub(crate) mod choice;
pub(crate) mod delivery;
pub use choice::purchase;
mod footprint;
pub mod period;
pub mod queue;
mod resale;
pub mod retained;
pub mod stream;
pub(crate) mod supply;
mod view;

pub(crate) fn schema() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| serde_json::from_str(include_str!("checks/graph.json")).unwrap())
}

fn list(v: &Value) -> R<&[Value]> {
    v.as_array()
        .filter(|a| a.len() <= 256)
        .map(Vec::as_slice)
        .ok_or((27, 0))
}

fn n(v: &Value) -> R<u64> {
    v.as_u64().ok_or((27, 0))
}

fn pin(v: &Value, len: usize) -> bool {
    v.as_str().is_some_and(|s| {
        s.len() == len
            && s.bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
    })
}

fn index(v: &Value, forecast: bool) -> R<BTreeMap<(u64, u64, String), &Value>> {
    let mut out = BTreeMap::new();
    for (i, row) in list(v)?.iter().enumerate() {
        if list(row)?.len() != if forecast { 5 } else { 2 } {
            return Err((27, i));
        }
        let [metric, subject, scope] = list(&row[0])? else {
            return Err((27, i));
        };
        let metric = n(metric)?;
        let spec = schema()["metrics"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r[0] == metric)
            .ok_or((27, i))?;
        n(&row[1])?;
        if !pin(scope, 64)
            || (forecast && (n(&row[2])? > 2 || !row[3].is_u64() || n(&row[4])? > n(&spec[5])?))
        {
            return Err((27, i));
        }
        let key = (metric, n(subject)?, scope.as_str().unwrap().to_owned());
        if out.insert(key, row).is_some() {
            return Err((27, i));
        }
    }
    Ok(out)
}

pub(crate) fn gate(predicted: &Value, observed: &Value) -> R<Value> {
    let expected = index(predicted, true)?;
    if expected.is_empty() {
        return Err((27, 1));
    }
    let mut actual = index(observed, false)?;
    let mut rows = vec![];
    for (key, f) in expected {
        let Some(row) = actual.remove(&key) else {
            rows.push(json!([f[0], 3, f[1], null, f[2], null]));
            continue;
        };
        let a = n(&f[1])?;
        let b = n(&row[1])?;
        let diff = a.abs_diff(b);
        let direction = if u128::from(diff) * 10000 <= u128::from(n(&f[4])?) * u128::from(a) {
            0
        } else if b > a {
            1
        } else {
            2
        };
        let code = if f[2] != direction {
            1
        } else if diff > n(&f[3])? {
            2
        } else {
            0
        };
        rows.push(json!([f[0], code, a, b, f[2], direction]));
    }
    for extra in actual.values() {
        rows.push(json!([extra[0], 4, null, extra[1], null, null]))
    }
    Ok(json!([
        62,
        rows.iter().all(|r| r[1] == 0),
        hash(&json!([schema(), predicted])),
        rows
    ]))
}

fn edges(v: &Value) -> R<BTreeSet<[u64; 3]>> {
    let mut out = BTreeSet::new();
    for (i, e) in list(v)?.iter().enumerate() {
        let [u, r, v] = list(e)? else {
            return Err((27, i));
        };
        if !out.insert([n(u)?, n(r)?, n(v)?]) {
            return Err((27, i));
        }
    }
    Ok(out)
}

fn delta(a: &Value, b: &Value) -> R<Value> {
    let a = edges(a)?;
    let b = edges(b)?;
    let removed: Vec<_> = a.difference(&b).collect();
    let added: Vec<_> = b.difference(&a).collect();
    let relation = 2 * u8::from(!added.is_empty()) + u8::from(!removed.is_empty());
    Ok(json!([62, relation, removed, added]))
}

fn baseline() -> &'static Value {
    static REFERENCE: OnceLock<Value> = OnceLock::new();
    REFERENCE.get_or_init(|| serde_json::from_str(include_str!("checks/reference.json")).unwrap())
}

fn policy(id: &Value) -> R<(&'static Value, Option<&'static Value>)> {
    n(id)?;
    let base = baseline();
    let link = list(&base["bindings"])?.iter().find(|row| row[0] == *id);
    let key = link.map(|r| &r[2]).unwrap_or(id);
    let current = list(&base["measurements"])?
        .iter()
        .find(|row| row[0] == *key)
        .ok_or((36, 0))?;
    Ok((current, link))
}

pub(crate) fn relative(subject: &Value, reference: &Value) -> R<Vec<Value>> {
    let (a, x) = policy(reference)?;
    let (b, y) = policy(subject)?;
    let change = delta(&a[2], &b[2])?;
    let relation = &schema()["relation"][n(&change[1])? as usize];
    let mut out = vec![json!([
        "policy_slots",
        subject,
        reference,
        relation,
        b[0],
        a[0]
    ])];
    for (base, target) in [(x, reference), (y, subject)] {
        if let Some(edge) = base {
            out.push(json!([
                target,
                edge[1],
                edge[2],
                edge[3],
                baseline()["bindings_at"]
            ]));
        }
    }
    for (i, key) in list(&schema()["metrics"])?[..4].iter().enumerate() {
        if a[1][i] != b[1][i] {
            let trend = if n(&a[1][i])? < n(&b[1][i])? {
                "more"
            } else {
                "less"
            };
            out.push(json!([key[0], trend, reference, a[1][i], subject, b[1][i]]))
        }
    }
    out.push(json!([
        "source",
        baseline()["source"],
        baseline()["compiler"]
    ]));
    for (kind, target, rows) in [
        ("removed", reference, &change[2]),
        ("added", subject, &change[3]),
    ] {
        for r in list(rows)? {
            let port = n(&r[1])?;
            out.push(json!([kind, target, r[0], port / 8, port % 8, r[2]]))
        }
    }
    Ok(out)
}

pub(crate) fn observed(args: &[Value]) -> R<Vec<Value>> {
    static DATA: OnceLock<Value> = OnceLock::new();
    let log = DATA
        .get_or_init(|| serde_json::from_str(include_str!("checks/observations.json")).unwrap());
    let mut result = vec![];
    if let [key] = args
        && key.is_u64()
    {
        choice::measured(key, &mut result)?;
    }
    for r in list(log)?.iter().chain(choice::records()?) {
        match args {
            [] => result.push(json!([r["source"], r["receipt"], r["coverage"]])),
            [id] if id.is_u64() => {
                for item in list(&r["observed"])? {
                    if item[0][0] == *id {
                        result.push(json!([item, r["coverage"], r["source"], r["receipt"]]))
                    }
                }
            }
            [run, Value::String(k)]
                if run.is_u64()
                    && matches!(
                        k.as_str(),
                        "host" | "artifact" | "producer" | "links" | "edges"
                    ) =>
            {
                if r["source"][1] == *run {
                    if k == "links" || k == "edges" {
                        result.extend_from_slice(list(&r[k])?)
                    } else {
                        result.push(r[k].clone())
                    }
                }
            }
            _ => return Err((27, 1)),
        }
    }
    Ok(result)
}

pub(crate) fn run(args: &[Value]) -> R<Value> {
    match args {
        [] => Ok(json!([62, schema()])),
        [op, a, b] if op == 1 => gate(a, b),
        [op, a, b] if op == 2 => delta(a, b),
        [op, tickets] if op == 3 => queue::plan(list(tickets)?),
        [op, rest @ ..] if op == 4 => Ok(json!([62, observed(rest)?])),
        [op, subject, reference] if op == 5 => Ok(json!([62, relative(subject, reference)?])),
        [op, rest @ ..] if op == 6 => Ok(json!([62, choice::choose(rest)?])),
        [op] if op == 7 => Ok(json!([19, choice::job()?])),
        [op, request @ ..] if op == 8 => Ok(json!([62, purchase::lower(request)?])),
        [op, request @ ..] if op == 9 => Ok(json!([62, choice::approval(request)?])),
        [op, profile] if op == 12 => Ok(json!([62, view::probe(profile)?])),
        [op, samples] if op == 13 => Ok(json!([62, bundle::score(samples)?])),
        [op, samples] if op == 15 => Ok(json!([62, stream::score(samples)?])),
        [op, report] if op == 16 => footprint::rank(report).ok_or((27, 0)),
        [op, groups, total] if op == 17 => resale::verify(groups, total).ok_or((27, 0)),
        [op, cycle, packed] if op == 18 => Ok(json!([62, period::score(cycle, packed)?])),
        [op, samples] if op == 19 => Ok(json!([62, retained::score(samples)?])),
        [op, report] if op == 14 => {
            let [[21, 3600, auto], debug, release]: [[u64; 3]; 3] =
                serde_json::from_value(report.clone()).map_err(|_| (27, 0))?
            else {
                return Err((27, 0));
            };
            if auto > 1 {
                return Err((27, 0));
            }
            let mut eligible = Vec::new();
            let mut skipped = Vec::new();
            for (i, [state, files, bytes]) in [debug, release].into_iter().enumerate() {
                if state == 3 && files > 0 {
                    eligible.push([i as u64, files, bytes]);
                } else if state > 5 || state == 4 || bytes != 0 || files != 0 {
                    return Err((27, i + 1));
                } else if state != 0 {
                    skipped.push([i as u64, state])
                }
            }
            Ok(
                json!([62,{"eligible":eligible,"held":skipped,"enrolled":auto==1,
                "host_recheck":(!eligible.is_empty()).then_some([21,1]),"dispatch":false,"authority":[]}]),
            )
        }
        [op, profile] if op == 11 => Ok(json!([62, view::reuse(profile)?])),
        [op, guards, raw, kind] if op == 10 && kind == 9 => {
            view::replay(guards, raw, true)?;
            Ok(json!([62, view::paired::triple("cycle", &raw["cycle"])?]))
        }
        [op, guards, raw, kind] if op == 10 && kind == 8 => {
            view::replay(guards, raw, true)?;
            Ok(json!([62, view::paired::fold(&raw["fold"])?]))
        }
        [op, guards, raw, kind] if op == 10 && kind == 7 => {
            Ok(json!([62, view::paired::decide(guards, raw)?]))
        }
        [op, guards, raw] if op == 10 => Ok(json!([62, view::replay(guards, raw, false)?])),
        [op, guards, raw, kind] if op == 10 && kind == 1 => {
            Ok(json!([62, view::replay(guards, raw, true)?]))
        }
        [op, guards, raw, kind] if op == 10 && kind == 2 => {
            Ok(json!([62, view::append(guards, raw)?]))
        }
        [op, guards, raw, kind] if op == 10 && kind == 3 => {
            Ok(json!([62, view::isolated(guards, raw)?]))
        }
        [op, guards, raw, kind] if op == 10 && kind == 4 => {
            Ok(json!([62, view::writes(guards, raw)?]))
        }
        [op, guards, raw, kind] if op == 10 && (kind == 5 || kind == 6) => {
            Ok(json!([62, view::program(guards, raw, kind == 6)?]))
        }
        _ => Err((27, 0)),
    }
}
