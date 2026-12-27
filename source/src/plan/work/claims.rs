use super::{BTreeMap, BTreeSet, Graph, Value, catalog, json, observe, split, ticket};

const FIXTURE: &str = "wtn-zyme/source/src/plan/fixtures/";

fn files<'a>(g: &'a Graph, id: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    let start = (id.to_owned(), "fixture".to_string(), String::new());
    g.data
        .edges
        .range(start..)
        .take_while(move |(a, r, _)| a == id && r == "fixture")
        .filter_map(|(_, _, p)| p.starts_with(FIXTURE).then_some(p.as_str()))
        .chain(g.tests_for(id))
}

fn root(parent: &mut [usize], mut n: usize) -> usize {
    while n != parent[n] {
        parent[n] = parent[parent[n]];
        n = parent[n];
    }
    n
}

fn join(parent: &mut [usize], a: usize, b: usize) {
    let a = root(parent, a);
    let b = root(parent, b);
    parent[a.max(b)] = a.min(b);
}

pub(super) fn groups(g: &Graph, ranks: &[usize]) -> Vec<Vec<usize>> {
    let mut owners = BTreeMap::new();
    let mut parent: Vec<_> = (0..ranks.len()).collect();
    let c = catalog();
    for (i, &rank) in ranks.iter().enumerate() {
        let id = &c.order[rank];
        for key in std::iter::once(c.items[id].family).chain(files(g, id)) {
            if let Some(prev) = owners.insert(key, i) {
                join(&mut parent, i, prev);
            }
        }
    }
    for (&key, &i) in &owners {
        let mut cursor = key;
        while let Some((folder, _)) = cursor.rsplit_once('/') {
            for path in [format!("{folder}.rs"), format!("{folder}/mod.rs")] {
                if let Some(&j) = owners.get(path.as_str()) {
                    join(&mut parent, i, j);
                }
            }
            cursor = folder;
        }
    }
    let mut out = BTreeMap::<usize, Vec<usize>>::new();
    for (i, &rank) in ranks.iter().enumerate() {
        out.entry(root(&mut parent, i)).or_default().push(rank);
    }
    out.into_values().collect()
}

pub(super) fn scope(g: &Graph, args: &[Value]) -> Option<Vec<Value>> {
    let (lane, changes) = match args {
        [lane] => (lane, None),
        [lane, paths] => (lane, Some(paths.as_array()?.as_slice())),
        _ => return None,
    };
    let [n, index, stamp] = lane.as_array()?.as_slice() else {
        return None;
    };
    let n = usize::try_from(n.as_u64()?).ok()?;
    let index = usize::try_from(index.as_u64()?).ok()?;
    let slots = split(g, &g.pending_batch().ranks, n)?;
    if observe::pins(g).ok()? != 0 || ticket(g, &slots)? != stamp.as_str()? {
        return Some(vec![json!(["hold", "stale_or_pins", ["work", n]])]);
    }
    let ranks = slots.get(index)?;
    paths(g, ranks, lane, index, changes)
}

pub(super) fn paths(
    g: &Graph,
    ranks: &[usize],
    lane: &Value,
    index: usize,
    changes: Option<&[Value]>,
) -> Option<Vec<Value>> {
    if ranks.is_empty() {
        return Some(vec![json!(["hold", "no_unowned_family"])]);
    }
    let c = catalog();
    let allowed: BTreeSet<_> = ranks
        .iter()
        .flat_map(|&rank| files(g, &c.order[rank]))
        .collect();
    if allowed.is_empty() || allowed.iter().any(|f| !g.files.contains_key(*f)) {
        return Some(vec![json!(["hold", "missing_paths"])]);
    }
    if let Some(delta) = changes {
        if delta.is_empty() || delta.len() > 64 {
            return None;
        }
        let changed: BTreeSet<_> = delta.iter().map(Value::as_str).collect::<Option<_>>()?;
        if let Some(unknown) = changed.difference(&allowed).next() {
            return Some(vec![json!(["hold", "outside_scope", unknown])]);
        }
        return Some(vec![json!([
            "within",
            lane,
            changed.len(),
            "advisory",
            "no_skip"
        ])]);
    }
    let mut rows = vec![
        json!({"lane":index,"paths":allowed.len(),"advisory":true,"exclusive":false,"dispatch":false,"outside":"hold"}),
    ];
    for file in allowed {
        let info = g.files.get(file)?;
        rows.push(json!([file, info.id, info.lines]));
    }
    Some(rows)
}
