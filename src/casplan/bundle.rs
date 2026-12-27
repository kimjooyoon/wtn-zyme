use super::*;

type State = BTreeMap<Key, Cell>;

fn state(v: &Value) -> Option<State> {
    let mut cells = BTreeMap::new();
    for v in rows(v, 1, 64)? {
        let cell = Cell::parse(v)?;
        if cells.insert(cell.key, cell).is_some() {
            return None;
        }
    }
    Some(cells)
}

struct Guards {
    patches: Vec<Cell>,
    changes: Vec<(Key, u64, u64)>,
}

fn check(cells: &State, v: &Value) -> Option<Guards> {
    let mut keys = BTreeSet::new();
    let mut patches = vec![];
    let mut changes = vec![];
    for item in rows(v, 1, 64)? {
        let patch = Cell::parse(item)?;
        let current = cells.get(&patch.key)?;
        if !keys.insert(patch.key) {
            return None;
        }
        if current.rev != patch.rev {
            changes.push((patch.key, patch.rev, current.rev));
        }
        patches.push(patch);
    }
    same_scope(keys.iter())?;
    Some(Guards { patches, changes })
}

pub(super) fn atomic(images: &Value, bundles: &Value) -> Option<Value> {
    let mut cells = state(images)?;
    let mut seen = BTreeSet::new();
    let mut replies = vec![];
    let mut left = 256usize;
    for bundle in rows(bundles, 1, 64)? {
        let [intent, writer, patches] = row(bundle)?;
        let intent = id(intent)?;
        id(writer)?;
        if !seen.insert(intent) {
            return None;
        }
        let guards = check(&cells, patches)?;
        left = left.checked_sub(guards.patches.len())?;
        if let Some(&(key, _, actual)) = guards.changes.first() {
            replies.push(json!([intent, false, [key, actual]]));
        } else {
            for patch in guards.patches {
                if !cells.get_mut(&patch.key)?.update(patch)? {
                    return None;
                }
            }
            replies.push(json!([intent, true, null]));
        }
    }
    let images: Vec<_> = cells.into_values().map(Cell::image).collect();
    Some(json!([images, replies]))
}

pub(super) fn excerpt(images: &Value, guards: &Value) -> Option<Value> {
    let changed = check(&state(images)?, guards)?.changes;
    let reread: Vec<_> = changed.iter().map(|r| r.0).collect();
    (!changed.is_empty()).then(|| json!([changed, reread]))
}

struct Access {
    intent: u64,
    read: BTreeSet<Key>,
    write: BTreeSet<Key>,
}

impl Access {
    fn conflicts(&self, other: &Self) -> bool {
        !self.write.is_disjoint(&other.write)
            || !self.read.is_disjoint(&other.write)
            || !self.write.is_disjoint(&other.read)
    }
}

pub(super) fn split(v: &Value) -> Option<Value> {
    let mut sets = vec![];
    let mut seen = BTreeSet::new();
    for bundle in rows(v, 1, 64)? {
        let [intent, read, write] = row(bundle)?;
        let intent = id(intent)?;
        let read = keys(read, 0)?;
        let write = keys(write, 1)?;
        same_scope(read.iter().chain(write.iter()))?;
        if !seen.insert(intent) {
            return None;
        }
        sets.push(Access {
            intent,
            read,
            write,
        });
    }
    let mut parallel = vec![];
    let mut conflicts = vec![];
    let mut visited = vec![false; sets.len()];
    for i in 0..sets.len() {
        if visited[i] {
            continue;
        }
        visited[i] = true;
        let mut stack = vec![i];
        let mut members = vec![];
        while let Some(k) = stack.pop() {
            members.push(k);
            for (j, set) in sets.iter().enumerate() {
                if !visited[j] && sets[k].conflicts(set) {
                    visited[j] = true;
                    stack.push(j);
                }
            }
        }
        if members.len() == 1 {
            parallel.push(sets[i].intent);
        } else {
            members.sort_unstable();
            conflicts.push(
                members
                    .into_iter()
                    .map(|k| sets[k].intent)
                    .collect::<Vec<_>>(),
            );
        }
    }
    Some(json!([parallel, conflicts]))
}
