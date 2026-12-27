use super::*;

fn changed<T: Eq>(a: &BTreeMap<Id, T>, b: &BTreeMap<Id, T>) -> BTreeSet<Id> {
    a.keys()
        .chain(b.keys())
        .copied()
        .filter(|key| a.get(key) != b.get(key))
        .collect()
}

fn affected(a: &Graph, b: &Graph) -> BTreeSet<Id> {
    let mut edited = changed(&a.nodes, &b.nodes);
    edited.extend(a.edges.symmetric_difference(&b.edges).map(|e| e.0));
    graph::upstream(a.edges.union(&b.edges).map(|&(s, _, d)| (s, d)), edited)
}

pub(super) fn cut(a: &Value, b: &Value, clients: &Value) -> Option<Value> {
    let (a, b) = (Graph::read(a)?, Graph::read(b)?);
    let old: BTreeSet<_> = a.nodes.keys().copied().collect();
    let new: BTreeSet<_> = b.nodes.keys().copied().collect();
    let clients = ids(clients)?;
    if clients
        .iter()
        .any(|key| !old.contains(key) && !new.contains(key))
    {
        return None;
    }
    let hit = affected(&a, &b);
    Some(json!({"added":&new-&old,"removed":&old-&new,"affected":hit,"roots":&clients & &hit}))
}

pub(super) fn widen(a: &Value, b: &Value, roots: &Value) -> Option<Value> {
    let (a, b) = (Graph::read(a)?, Graph::read(b)?);
    let mut widened = Vec::new();
    let mut budget = 4096_usize;
    for root in ids(roots)? {
        let prior = a.paths(root).unwrap_or_default();
        let extra: Vec<_> = b
            .paths(root)?
            .into_iter()
            .filter(|(bit, _)| !prior.contains_key(bit))
            .collect();
        if !extra.is_empty() {
            for (_, path) in &extra {
                budget = budget.checked_sub(path.len())?;
            }
            widened.push((root, extra));
        }
    }
    Some(json!(widened))
}

pub(super) fn peers(a: &Value, b: &Value, links: &Value) -> Option<Value> {
    let (old, new) = (pins(a)?, pins(b)?);
    let owners = old.keys().chain(new.keys()).copied().collect();
    let imports = imports(links, &owners)?;
    let changes = changed(&old, &new);
    let stale = graph::upstream(imports, changes.clone());
    Some(json!({"changed":changes,"affected":stale}))
}

#[derive(PartialEq, Eq)]
struct Goal {
    obligation: Id,
    inputs: Vec<Id>,
}

fn goal(g: &Graph, root: Id, obligation: &Value, inputs: &Value) -> Option<Goal> {
    g.nodes.get(&root)?;
    let inputs = list(inputs)?.iter().map(id).collect::<Option<Vec<_>>>()?;
    if inputs.len() > 32 || inputs.iter().any(|key| !g.nodes.contains_key(key)) {
        return None;
    }
    Some(Goal {
        obligation: id(obligation)?,
        inputs,
    })
}

pub(super) fn evidence(a: &Value, b: &Value, proofs: &Value, goals: &Value) -> Option<Value> {
    let (a, b) = (Graph::read(a)?, Graph::read(b)?);
    let stale = affected(&a, &b);
    let mut current = BTreeMap::new();
    for item in list(goals)? {
        let [key, obligation, inputs] = row(item)?;
        let root = id(key)?;
        if current
            .insert(root, goal(&b, root, obligation, inputs)?)
            .is_some()
        {
            return None;
        }
    }
    let mut known = BTreeSet::new();
    let mut surviving = BTreeSet::new();
    for proof in list(proofs)? {
        let [witness, key, obligation, inputs] = row(proof)?;
        let (witness, root) = (id(witness)?, id(key)?);
        let old = goal(&a, root, obligation, inputs)?;
        if !known.insert(witness) {
            return None;
        }
        if !stale.contains(&root)
            && current.get(&root) == Some(&old)
            && old.inputs.iter().all(|i| !stale.contains(i))
        {
            surviving.insert(witness);
        }
    }
    Some(json!(surviving))
}
