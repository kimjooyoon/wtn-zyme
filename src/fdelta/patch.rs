use super::*;
use graph::{Edge, Node};

fn node(v: &Value) -> Option<Option<Node>> {
    if v.is_null() {
        return Some(None);
    }
    let [ir, effect] = row(v)?;
    Some(Some((id(ir)?, mask(effect)?)))
}

struct Patch {
    nodes: BTreeMap<Id, (Option<Node>, Option<Node>)>,
    edges: BTreeMap<Edge, bool>,
}

impl Patch {
    fn read(v: &Value) -> Option<Self> {
        let [changes, links] = row(v)?;
        let mut nodes = BTreeMap::new();
        let mut edges = BTreeMap::new();
        for change in list(changes)? {
            let [key, before, after] = row(change)?;
            let (before, after) = (node(before)?, node(after)?);
            if before == after || nodes.insert(id(key)?, (before, after)).is_some() {
                return None;
            }
        }
        for link in list(links)? {
            let [src, kind, dst, add] = row(link)?;
            let edge = graph::edge(src, kind, dst)?;
            if edges.insert(edge, add.as_bool()?).is_some() {
                return None;
            }
        }
        Some(Self { nodes, edges })
    }

    fn apply(&self, g: &Graph) -> Option<Graph> {
        let mut next = g.clone();
        for (&key, &(before, after)) in &self.nodes {
            if next.nodes.get(&key).copied() != before {
                return None;
            }
            if let Some(n) = after {
                next.nodes.insert(key, n);
            } else {
                next.nodes.remove(&key);
            }
        }
        for (&edge, &add) in &self.edges {
            let changed = if add {
                next.edges.insert(edge)
            } else {
                next.edges.remove(&edge)
            };
            if !changed {
                return None;
            }
        }
        next.checked()
    }
}

pub(super) fn parallel(g: &Value, a: &Value, b: &Value) -> Option<Value> {
    let parent = Graph::read(g)?;
    let (a, b) = (Patch::read(a)?, Patch::read(b)?);
    let left = a.apply(&parent)?;
    let right = b.apply(&parent)?;
    let forward = b.apply(&left);
    let backward = a.apply(&right);
    let merged = forward.filter(|g| Some(g) == backward.as_ref());
    Some(json!({"commutes":merged.is_some(),"root":merged.as_ref().map(Graph::root)}))
}

pub(super) fn inverse(g: &Value, edit: &Value, reverse: &Value) -> Option<Value> {
    let parent = Graph::read(g)?;
    let updated = Patch::read(edit)?.apply(&parent)?;
    let undone = Patch::read(reverse)?.apply(&updated)?;
    let restored = undone == parent;
    Some(json!({"restored":restored,"root":restored.then(||undone.root())}))
}
