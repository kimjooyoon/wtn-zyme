use super::*;

#[derive(Default)]
struct Cohort {
    readers: BTreeSet<u64>,
    slots: BTreeSet<u64>,
}

impl Cohort {
    fn reserve(&mut self, v: &Value) -> Option<Host> {
        let owner = host(v)?;
        (self.readers.insert(owner[1]) && self.slots.insert(owner[2])).then_some(owner)
    }
}

pub(super) fn share(root: &Root, readers: &Value) -> Option<Value> {
    let mut cohort = Cohort::default();
    let mut handles = Vec::new();
    for v in list(readers, 1, MAX)? {
        handles.push(root.handle(cohort.reserve(v)?)?);
    }
    Some(json!([root.rev, handles]))
}

pub(super) fn images(v: &Value) -> Option<BTreeMap<u64, Root>> {
    let mut roots = BTreeMap::new();
    let mut view = None;
    for image in list(v, 0, 16)? {
        let root = Root::load(image)?;
        if *view.get_or_insert(root.view) != root.view || roots.insert(root.rev, root).is_some() {
            return None;
        }
    }
    Some(roots)
}

pub(super) fn after_ack(
    owner: Host,
    ack: &Value,
    roots: &BTreeMap<u64, impl std::borrow::Borrow<Root>>,
) -> Option<Value> {
    let (view, rev) = pair(ack)?;
    let floor = positive(rev)?;
    if positive(view)? != owner[0] || roots.values().any(|root| root.borrow().view != owner[0]) {
        return None;
    }
    Some(match roots.range(floor..).next_back() {
        Some((_, root)) => json!(["ready", root.borrow().handle(owner)?]),
        None => json!(["wait", floor]),
    })
}

pub(super) fn recover(root: &Root, owner: Host, saved: &Value, cursor: &Value) -> Option<Value> {
    let (rev, identity) = pair(saved)?;
    positive(rev)?;
    fingerprint(identity)?;
    let (pos, token) = pair(cursor)?;
    if positive(pos)? >= MAX as u64 {
        return None;
    }
    fingerprint(token)?;
    let active = root.handle(owner)?;
    Some(
        if active == *saved && root.position(saved, cursor).is_some() {
            json!(["resume", active, cursor])
        } else {
            json!(["restart", active, null])
        },
    )
}

pub(super) fn handoff(
    roots: &BTreeMap<u64, impl std::borrow::Borrow<Root>>,
    outgoing: &Value,
    incoming: &Value,
) -> Option<Value> {
    let mut cohort = Cohort::default();
    let mut release = BTreeSet::new();
    let mut pinned = Vec::new();
    for pin in list(outgoing, 1, MAX)? {
        let [reader, handle, cursor] = pin.as_array()?.as_slice() else {
            return None;
        };
        let root: &Root = roots.get(&positive(pair(handle)?.0)?)?.borrow();
        let owner = cohort.reserve(reader)?;
        if root.handle(owner)? != *handle {
            return None;
        }
        let at = root.position(handle, cursor)?;
        release.insert(root.rev);
        pinned.push((root, at));
    }
    let incoming = list(incoming, pinned.len(), pinned.len())?;
    let mut replacements = Vec::new();
    for ((root, at), target) in pinned.into_iter().zip(incoming) {
        if target.is_null() {
            replacements.push(Value::Null);
            continue;
        }
        let handle = root.handle(cohort.reserve(target)?)?;
        let cursor = (at != 0).then(|| root.cursor(&handle, at));
        replacements.push(json!([handle, cursor]));
        release.remove(&root.rev);
    }
    Some(json!({"replacements":replacements,"release_revisions":release}))
}
