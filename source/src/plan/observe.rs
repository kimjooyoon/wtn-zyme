use crate::{BTreeSet, Graph, Result, Value, json};
use std::{sync::Barrier, thread, time::Instant};

const READERS: usize = 8;
const LOOKUPS: usize = 128;
const SOURCE: &str = include_str!("../../../ci/source.json");

pub(super) fn pins(g: &Graph) -> Result<usize> {
    let source: Value = serde_json::from_str(SOURCE)?;
    let mut expected = BTreeSet::from(["wtn-zyme"]);
    let mut wrong = usize::from(!g.repos.contains_key("wtn-zyme"));
    for row in source.as_array().ok_or("source")? {
        let id = row[0].as_str().ok_or("id")?;
        let revision = row[2].as_str().ok_or("pin")?;
        if !expected.insert(id) || g.repos.get(id).map(String::as_str) != Some(revision) {
            wrong += 1;
        }
    }
    wrong += g
        .repos
        .keys()
        .filter(|key| !expected.contains(key.as_str()))
        .count();
    Ok(wrong)
}

fn scan(g: &Graph, key: &str, limit: usize) -> Result<(usize, usize, usize)> {
    let mut query = json!(["features", key, limit]);
    let mut ids = BTreeSet::new();
    let mut max = 0;
    let mut duplicates = 0;
    let mut leaks = 0;
    loop {
        let page = g.ask(&query).ok_or("features")?;
        let bytes = serde_json::to_vec(&page)?.len() + 1;
        if bytes > limit {
            return Err("page".into());
        }
        max = max.max(bytes);
        let rows = page[3].as_array().ok_or("rows")?;
        if rows.is_empty() {
            return Err("empty".into());
        }
        for row in rows {
            let id = row[0].as_str().ok_or("identifier")?;
            if !ids.insert(id.to_owned()) {
                duplicates += 1;
            }
        }
        if page[2].is_null() {
            break;
        }
        let other = json!(["features", "unrelated#", limit, page[2]]);
        leaks += usize::from(g.ask(&other).is_some());
        if query[3] == page[2] {
            return Err("cursor".into());
        }
        query = json!(["features", key, limit, page[2]]);
    }
    let expected: BTreeSet<_> = g
        .inventory
        .live
        .keys()
        .chain(g.inventory.historical.keys())
        .filter(|x| x.starts_with(key))
        .cloned()
        .collect();
    if ids != expected {
        return Err("inventory".into());
    }
    Ok((max, duplicates, leaks))
}

fn concurrent(g: &Graph, queries: &[Value]) -> Result<usize> {
    let barrier = Barrier::new(READERS);
    let expected: Vec<_> = queries
        .iter()
        .map(|q| g.ask(q))
        .collect::<Option<_>>()
        .ok_or("lookup")?;
    thread::scope(|scope| {
        let read = || {
            barrier.wait();
            queries
                .iter()
                .zip(&expected)
                .filter(|(q, answer)| g.ask(q).as_ref() != Some(*answer))
                .count()
        };
        let joins = (0..READERS).map(|_| scope.spawn(read)).collect::<Vec<_>>();
        joins
            .into_iter()
            .map(|j| j.join().map_err(|_| "reader".into()))
            .sum()
    })
}

fn routes(g: &Graph) -> (usize, usize) {
    let mut linked = BTreeSet::new();
    let mut failed = 0;
    for (a, r, b) in &g.data.edges {
        if r.starts_with("feature.") && g.data.nodes.contains(a) {
            linked.insert(b);
        } else if matches!(r.as_str(), "src" | "mcp") && g.data.files.contains(b) {
            linked.insert(a);
        }
    }
    let dangling = g
        .inventory
        .live
        .keys()
        .filter(|id| !linked.contains(*id))
        .count();
    for s in &super::STAGES {
        for &id in s.requires.iter().chain(s.features) {
            let end = if g.inventory.live.contains_key(id) {
                id.to_owned()
            } else {
                format!("pending:{id}")
            };
            let page = g.ask(&json!(["route", [s.node(), end]]));
            if page.is_none_or(|p| p[1] != 1) {
                failed += 1;
            }
        }
    }
    for spec in super::catalog().specs.values() {
        for dep in spec["needs"].as_array().unwrap() {
            let id = dep.as_str().unwrap();
            if !g.inventory.live.contains_key(id) && !super::families().contains(id) {
                failed += 1;
            }
        }
    }
    for (id, leaf) in &super::catalog().items {
        if !g.data.defs.get(id).is_some_and(|d| {
            d.iter().any(|(file, first, last)| {
                g.files
                    .get(file)
                    .is_some_and(|f| *first > 0 && first <= last && *last <= f.lines)
            })
        }) {
            failed += 1;
        }
        if !g.data.edges.contains(&(
            id.clone(),
            "judged_by".into(),
            format!("metric/{}", leaf.check.0),
        )) || !g.data.edges.contains(&(
            id.clone(),
            "state".into(),
            format!("state/{}", g.inventory.state(id)),
        )) {
            failed += 1;
        }
    }
    (dangling, failed)
}

pub fn measure(g: &Graph) -> Result<Value> {
    let (max, duplicates, leaks) = scan(g, "", 4096)?;
    let (dangling, failed) = routes(g);
    let ids: Vec<_> = g.inventory.live.keys().collect();
    if ids.is_empty() {
        return Err("empty".into());
    }
    let queries: Vec<_> = (0..LOOKUPS)
        .map(|i| json!(["features", ids[i * ids.len() / LOOKUPS], 768]))
        .collect();
    let divergent = concurrent(g, &queries[..8])?;
    let mut times = Vec::with_capacity(LOOKUPS);
    for q in &queries {
        let now = Instant::now();
        let p = g.ask(q).ok_or("query")?;
        let n = serde_json::to_vec(&p)?.len() + 1;
        let cost = now.elapsed().as_nanos().div_ceil(1000);
        if n > 768 || p[3][0][0] != q[1] {
            return Err("lookup".into());
        }
        times.push(cost);
    }
    times.sort_unstable();
    Ok(
        json!({"repos":g.repos.len(),"missing_pins":pins(g)?,"dangling_features":dangling,
        "duplicate_ids":duplicates,"failed_routes":failed,"cursor_leaks":leaks,"page_bytes_max":max,
        "readers":READERS,"divergent_reads":divergent,"query_p95_us":times[(LOOKUPS*95).div_ceil(100)-1]}),
    )
}
