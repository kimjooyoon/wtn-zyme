use super::*;

pub(super) fn next<K: Copy + Ord>(
    groups: &mut BTreeMap<K, VecDeque<u64>>,
    cursor: Option<K>,
) -> Option<(K, &mut VecDeque<u64>)> {
    let key = *groups
        .keys()
        .find(|&&k| cursor.is_none_or(|c| k > c))
        .or_else(|| groups.keys().next())?;
    Some((key, groups.get_mut(&key)?))
}

pub(super) fn credit(jobs: &Value, credits: &Value) -> Option<Value> {
    let mut accounts = BTreeMap::new();
    for account in rows(credits, 1, 64)? {
        let [target, carry, quantum] = row(account)?;
        let carry = bounded(carry, 0, 1_000_000)?;
        let quantum = bounded(quantum, 1, 1_000_000)?;
        if accounts
            .insert(key(target)?, (carry + quantum, quantum))
            .is_some()
        {
            return None;
        }
    }
    let mut tickets = BTreeSet::new();
    let mut blocked = BTreeSet::new();
    let mut ready = vec![];
    let mut pending = vec![];
    for job in rows(jobs, 1, 64)? {
        let [ticket, target, cost] = row(job)?;
        let ticket = id(ticket)?;
        if !tickets.insert(ticket) {
            return None;
        }
        let k = key(target)?;
        let (balance, _) = accounts.get_mut(&k)?;
        let cost = bounded(cost, 1, 1_000_000)?;
        if blocked.contains(&k) || *balance < cost {
            blocked.insert(k);
            pending.push(ticket);
        } else {
            *balance -= cost;
            ready.push(ticket);
        }
    }
    let carry: Vec<_> = accounts
        .into_iter()
        .map(|(key, (n, q))| (key, if blocked.contains(&key) { n } else { 0 }, q))
        .collect();
    Some(json!([ready, carry, pending]))
}

fn ancestry(tree: &Value) -> Option<BTreeMap<u64, u64>> {
    let mut parents = BTreeMap::new();
    for link in rows(tree, 1, 256)? {
        let [node, parent] = row(link)?;
        let parent = if parent.is_null() {
            None
        } else {
            Some(id(parent)?)
        };
        if parents.insert(id(node)?, parent).is_some() {
            return None;
        }
    }
    let mut roots = BTreeMap::new();
    for &node in parents.keys() {
        let mut current = node;
        let mut path = BTreeSet::new();
        while let Some(next) = *parents.get(&current)? {
            if !path.insert(current) {
                return None;
            }
            current = next;
        }
        roots.insert(node, current);
    }
    Some(roots)
}

pub(super) fn roots(tree: &Value, jobs: &Value, last: &Value, turns: &Value) -> Option<Value> {
    let roots = ancestry(tree)?;
    let mut cursor = if last.is_null() {
        None
    } else {
        let root = id(last)?;
        if roots.get(&root) != Some(&root) {
            return None;
        }
        Some(root)
    };
    let mut seen = BTreeSet::new();
    let mut groups = BTreeMap::<u64, VecDeque<u64>>::new();
    for job in rows(jobs, 1, 64)? {
        let [ticket, node] = row(job)?;
        let ticket = id(ticket)?;
        if !seen.insert(ticket) {
            return None;
        }
        let root = *roots.get(&id(node)?)?;
        groups.entry(root).or_default().push_back(ticket);
    }
    let mut ordered = vec![];
    for _ in 0..bounded(turns, 1, 64)? {
        let Some((root, q)) = next(&mut groups, cursor) else {
            break;
        };
        cursor = Some(root);
        ordered.push([root, q.pop_front()?]);
        if q.is_empty() {
            groups.remove(&root);
        }
    }
    Some(json!(ordered))
}

pub(super) fn age(jobs: &Value, now: &Value, limit: &Value) -> Option<Value> {
    let now = now.as_u64()?;
    let limit = bounded(limit, 1, 1_000_000)?;
    let mut seen = BTreeSet::new();
    let mut choices = vec![];
    for job in rows(jobs, 1, 64)? {
        let [ticket, priority, arrival] = row(job)?;
        let ticket = id(ticket)?;
        let priority = bounded(priority, 0, 3)?;
        let arrival = bounded(arrival, 0, now)?;
        if !seen.insert(ticket) {
            return None;
        }
        let due = arrival.checked_add(limit)?;
        let late = now >= due;
        let effective = if late {
            3
        } else {
            (priority + 3 * (now - arrival) / limit).min(3)
        };
        choices.push(((!late, 3 - effective, due), (ticket, due, late)));
    }
    let (_, result) = choices.into_iter().min_by_key(|r| r.0)?;
    Some(json!(result))
}

pub(super) fn locks(bundles: &Value) -> Option<Value> {
    let mut seen = BTreeSet::new();
    let mut plan = vec![];
    for bundle in rows(bundles, 1, 64)? {
        let [ticket, targets] = row(bundle)?;
        let ticket = id(ticket)?;
        let order = keys(targets, 1)?;
        same_scope(order.iter())?;
        if !seen.insert(ticket) {
            return None;
        }
        plan.push((ticket, order));
    }
    Some(json!(plan))
}
