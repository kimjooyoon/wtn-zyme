use super::*;
use std::collections::VecDeque;

pub(crate) type Edge = (Id, &'static str, Id);
pub(crate) type Node = (Id, u8);

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Graph {
    pub(crate) nodes: BTreeMap<Id, Node>,
    pub(crate) edges: BTreeSet<Edge>,
}

pub(crate) fn edge(a: &Value, kind: &Value, b: &Value) -> Option<Edge> {
    let k = match kind.as_str()? {
        "alias" => "alias",
        "call" => "call",
        _ => return None,
    };
    Some((id(a)?, k, id(b)?))
}

fn edges(v: &Value) -> Option<BTreeSet<Edge>> {
    let mut out = BTreeSet::new();
    for item in list(v)? {
        let [a, kind, b] = row(item)?;
        if !out.insert(edge(a, kind, b)?) {
            return None;
        }
    }
    Some(out)
}

pub(crate) fn upstream(
    links: impl IntoIterator<Item = (Id, Id)>,
    mut affected: BTreeSet<Id>,
) -> BTreeSet<Id> {
    let mut clients = BTreeMap::<Id, Vec<Id>>::new();
    for (a, b) in links {
        clients.entry(b).or_default().push(a);
    }
    let mut wave: Vec<_> = affected.iter().copied().collect();
    while let Some(next) = wave.pop() {
        if let Some(parents) = clients.get(&next) {
            for &parent in parents {
                if affected.insert(parent) {
                    wave.push(parent);
                }
            }
        }
    }
    affected
}

impl Graph {
    pub(crate) fn read(v: &Value) -> Option<Self> {
        let [items, links] = row(v)?;
        let mut nodes = BTreeMap::new();
        for item in list(items)? {
            let [key, ir, bits] = row(item)?;
            if nodes.insert(id(key)?, (id(ir)?, mask(bits)?)).is_some() {
                return None;
            }
        }
        Self {
            nodes,
            edges: edges(links)?,
        }
        .checked()
    }

    pub(crate) fn checked(self) -> Option<Self> {
        if self.nodes.len() > LIMIT || self.edges.len() > LIMIT {
            return None;
        }
        let mut aliases = BTreeMap::new();
        let mut callers = BTreeSet::new();
        for &(src, kind, dst) in &self.edges {
            if !self.nodes.contains_key(&src) || !self.nodes.contains_key(&dst) {
                return None;
            }
            if kind == "alias" {
                if aliases.insert(src, dst).is_some() {
                    return None;
                }
            } else {
                callers.insert(src);
            }
        }
        let mut resolved = BTreeSet::new();
        for &start in aliases.keys() {
            if callers.contains(&start) {
                return None;
            }
            let mut seen = BTreeSet::new();
            let mut at = start;
            while let Some(&target) = aliases.get(&at) {
                if resolved.contains(&at) {
                    break;
                }
                if !seen.insert(at) {
                    return None;
                }
                at = target;
            }
            resolved.extend(seen);
        }
        Some(self)
    }

    pub(crate) fn root(&self) -> String {
        let nodes: Vec<_> = self
            .nodes
            .iter()
            .map(|(key, (ir, bits))| (key, ir, bits))
            .collect();
        crate::library::hash(&json!([nodes, self.edges]))
    }

    fn walk(&self, root: Id) -> Option<Vec<Edge>> {
        self.nodes.get(&root)?;
        let mut queue = VecDeque::from([root]);
        let mut seen = BTreeSet::from([root]);
        let mut result = Vec::new();
        while let Some(src) = queue.pop_front() {
            for &link in self.edges.range((src, "", 0)..).take_while(|e| e.0 == src) {
                result.push(link);
                if seen.insert(link.2) {
                    queue.push_back(link.2);
                }
            }
        }
        Some(result)
    }

    pub(crate) fn paths(&self, root: Id) -> Option<BTreeMap<u8, Vec<Id>>> {
        let mut parent = BTreeMap::from([(root, root)]);
        let mut order = vec![root];
        for (src, _, dst) in self.walk(root)? {
            if let std::collections::btree_map::Entry::Vacant(slot) = parent.entry(dst) {
                slot.insert(src);
                order.push(dst);
            }
        }
        let mut paths = BTreeMap::new();
        for i in order {
            for bit in [1, 2, 4] {
                if self.nodes[&i].1 & bit == 0 || paths.contains_key(&bit) {
                    continue;
                }
                let mut path = vec![i];
                let mut at = i;
                while at != root {
                    at = parent[&at];
                    path.push(at);
                }
                path.reverse();
                paths.insert(bit, path);
            }
        }
        Some(paths)
    }
}

pub(super) fn effect(graph: &Value, root: &Value) -> Option<Value> {
    let paths = Graph::read(graph)?.paths(id(root)?)?;
    Some(json!([
        paths.keys().copied().sum::<u8>(),
        paths.into_iter().collect::<Vec<_>>()
    ]))
}

pub(super) fn absence(
    graph: &Value,
    removed: &Value,
    unsupported: &Value,
    allow: &Value,
    key: &Value,
) -> Option<Value> {
    let graph = Graph::read(graph)?;
    let (gone, unsupported, allow, key) =
        (ids(removed)?, ids(unsupported)?, mask(allow)?, id(key)?);
    if !gone.is_disjoint(&unsupported)
        || gone
            .union(&unsupported)
            .any(|n| graph.nodes.contains_key(n))
    {
        return None;
    }
    let (reason, bits) = if gone.contains(&key) {
        ("removed", 0)
    } else if unsupported.contains(&key) {
        ("unsupported", 0)
    } else if graph.nodes.contains_key(&key) {
        let needed = graph.paths(key)?.keys().copied().sum::<u8>() & !allow;
        (if needed == 0 { "available" } else { "denied" }, needed)
    } else {
        ("unknown", 0)
    };
    Some(json!([reason, bits]))
}

pub(super) fn slice(
    graph: &Value,
    root: &Value,
    known: &Value,
    bytes: &Value,
    reserve: &Value,
) -> Option<Value> {
    let graph = Graph::read(graph)?;
    let known = edges(known)?;
    if !known.is_subset(&graph.edges) {
        return None;
    }
    let allowed = bytes
        .as_u64()
        .filter(|n| (1..=4096).contains(n))?
        .checked_sub(reserve.as_u64()?)? as usize;
    let candidates: Vec<_> = graph
        .walk(id(root)?)?
        .into_iter()
        .filter(|e| !known.contains(e))
        .collect();
    let wrap = |n| json!({"edges":&candidates[..n],"more":n<candidates.len()});
    let mut used = serde_json::to_vec(&crate::tranche::envelope(&wrap(0)))
        .ok()?
        .len();
    if used > allowed {
        return None;
    }
    for (i, e) in candidates.iter().enumerate() {
        used += usize::from(i > 0)
            + serde_json::to_vec(e).ok()?.len()
            + usize::from(i + 1 == candidates.len());
        if used > allowed {
            return (i > 0).then(|| wrap(i));
        }
    }
    Some(wrap(candidates.len()))
}
