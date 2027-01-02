use crate::{R, Value, json};
use std::collections::BTreeSet;

type Group = (&'static str, usize, &'static str);
type Module = (&'static str, usize, &'static str, &'static [u16]);

include!("table.rs");

pub fn blood_sources() -> impl Iterator<Item = (&'static str, &'static str)> {
    MODULES.iter().map(|m| (m.0, m.2))
}

pub fn blood_scopes() -> impl Iterator<Item = (&'static str, usize, &'static str)> {
    GROUPS.iter().copied()
}

pub fn blood_modules() -> impl Iterator<
    Item = (
        &'static str,
        &'static str,
        impl Iterator<Item = &'static str>,
    ),
> {
    MODULES.iter().map(|&(key, group, _, deps)| {
        (
            key,
            GROUPS[group].0,
            deps.iter().map(|&i| MODULES[i as usize].0),
        )
    })
}

fn key(s: &Value) -> R<&str> {
    s.as_str()
        .filter(|k| !k.is_empty() && k.len() <= 128 && k.is_ascii())
        .ok_or((27, 0))
}

fn module(path: &str) -> R<usize> {
    MODULES
        .binary_search_by_key(&path, |m| m.0)
        .map_err(|_| (36, 0))
}

fn page<T>(
    columns: &[&str],
    offset: &Value,
    rows: impl Iterator<Item = T>,
    encode: impl Fn(T) -> Value,
) -> R<Value> {
    let start = offset
        .as_u64()
        .and_then(|v| usize::try_from(v).ok())
        .ok_or((27, 0))?;
    let mut items = Vec::with_capacity(4);
    let mut total = 0;
    for row in rows {
        if total >= start && items.len() < 4 {
            items.push(encode(row));
        }
        total += 1;
    }
    if start > total {
        return Err((27, 0));
    }
    loop {
        let end = start + items.len();
        let reply = json!({"v":1,"status":"index_only","columns":columns,"rows":items,
            "total":total,"next":(end < total).then_some(end)});
        if reply.to_string().len() <= 310 {
            return Ok(reply);
        }
        if items.len() <= 1 {
            return Err((4, 0));
        }
        items.pop();
    }
}

fn parents(i: usize) -> impl Iterator<Item = usize> {
    MODULES
        .iter()
        .enumerate()
        .filter_map(move |(id, m)| m.3.contains(&(i as u16)).then_some(id))
}

fn affected(mut stack: Vec<usize>) -> BTreeSet<usize> {
    let mut seen = [false; MODULES.len()];
    let mut groups = BTreeSet::new();
    while let Some(i) = stack.pop() {
        if !seen[i] {
            seen[i] = true;
            groups.insert(MODULES[i].1);
            stack.extend(parents(i));
        }
    }
    groups
}

pub(super) fn query(args: &[Value]) -> R<Value> {
    if KERNEL != crate::BLOOD_LEAN_REVISION {
        return Err((36, 0));
    }
    match args {
        [] => Ok(
            json!({"status":"index_only","modules":MODULES.len(),"groups":GROUPS.len(),
            "roots":GROUPS.iter().map(|g|g.1).sum::<usize>(),
            "ops":[["find","part",0],["show","path"],["edges","path",0],
            ["impact","path|paths",0],["groups",0],["members","scope",0],["coverage","scope"],["edits"],["live","scope|offset"],["reject","scope",0]]}),
        ),
        [op, arg] if op == "coverage" => {
            let group = key(arg)?;
            let i = GROUPS
                .binary_search_by_key(&group, |g| g.0)
                .map_err(|_| (36, 0))?;
            let (scope, roots, pin) = GROUPS[i];
            Ok(
                json!({"status":"index_only","scope":scope,"roots":roots,"index_sha256":pin,
                "argv":["cargo","run","--quiet","--offline","--locked","--example","blood","--","coverage",scope],
                "input":"target/evidence/blood.json","replay":false,"current":null}),
            )
        }
        [op, offset] if op == "live" && offset.is_u64() => page(
            &["scope", "source"],
            offset,
            super::live::CAPTURES.iter(),
            |item| json!([item.scope, item.source]),
        ),
        [op, k] if op == "live" => super::live::query(key(k)?),
        [op, k, offset] if op == "reject" => {
            let item = super::live::capture(key(k)?).ok_or((36, 0))?;
            let source = super::live::refusals(item.scope).ok_or((36, 0))?;
            let claims = super::live::excluded(source)?;
            page(
                &["theorem", "excluded_claim"],
                offset,
                claims.into_iter(),
                |row| json!(row),
            )
        }
        [op] if op == "edits" => Ok(
            json!({"status":"index_only","domain":["proof/**/*.lean","verification/**/*.lean"],
            "plan":["sh","ci/blood/check.sh","edits"],"run":["sh","ci/blood/check.sh","edits","NEW_DIR"],
            "full":["sh","ci/blood/check.sh","all","NEW_DIR"],
            "current":null}),
        ),
        [op, offset] if op == "groups" => page(
            &["scope", "modules", "roots"],
            offset,
            GROUPS.iter().enumerate(),
            |(i, g)| json!([g.0, MODULES.iter().filter(|m| m.1 == i).count(), g.1]),
        ),
        [op, path] if op == "show" => {
            let (path, group, source, _) = MODULES[module(key(path)?)?];
            let (scope, roots, pin) = GROUPS[group];
            Ok(json!({"status":"index_only","source":path,"sha256":source,
                "scope":scope,"roots":roots,"index_sha256":pin,"current":null}))
        }
        [op, term, offset] if op == "find" || op == "members" => {
            let term = key(term)?;
            if op == "members" && GROUPS.binary_search_by_key(&term, |g| g.0).is_err() {
                return Err((36, 0));
            }
            page(
                &["source", "scope"],
                offset,
                MODULES.iter().filter(|m| {
                    if op == "members" {
                        GROUPS[m.1].0 == term
                    } else {
                        m.0.as_bytes()
                            .windows(term.len())
                            .any(|s| s.eq_ignore_ascii_case(term.as_bytes()))
                    }
                }),
                |m| json!([m.0, GROUPS[m.1].0]),
            )
        }
        [op, path, offset] if op == "edges" => {
            let i = module(key(path)?)?;
            let deps = MODULES[i]
                .3
                .iter()
                .map(|&j| ["imports", MODULES[j as usize].0]);
            page(
                &["relation", "source"],
                offset,
                deps.chain(parents(i).map(|j| ["used_by", MODULES[j].0])),
                |row| json!(row),
            )
        }
        [op, path, offset] if op == "impact" => {
            let inputs = match path.as_array() {
                Some(v) if (1..=64).contains(&v.len()) => v.as_slice(),
                Some(_) => return Err((27, 0)),
                None => std::slice::from_ref(path),
            };
            let groups = affected(inputs.iter().map(|v| module(key(v)?)).collect::<R<_>>()?);
            page(&["affected_scope"], offset, groups.into_iter(), |j| {
                json!([GROUPS[j].0])
            })
        }
        _ => Err((27, 0)),
    }
}
