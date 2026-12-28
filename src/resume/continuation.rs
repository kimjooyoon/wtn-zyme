use super::*;

fn branch(actions: &Value, attempts: &Value, grants: &Value, witness: bool) -> Option<Value> {
    Branch::<&str>::parse(actions, attempts)?.query(grants, witness)
}

pub(crate) enum Branch<T> {
    Held(T),
    Options(Vec<(T, u64)>),
}

impl<T: AsRef<str>> Branch<T> {
    pub(crate) fn parse<'a>(actions: &'a Value, attempts: &'a Value) -> Option<Self>
    where
        T: From<&'a str>,
    {
        let [intent, actions] = list(actions)? else {
            return None;
        };
        let [subject, attempts] = list(attempts)? else {
            return None;
        };
        if digest(intent)? != digest(subject)? {
            return None;
        }
        let mut kinds = BTreeMap::new();
        let mut choices = Vec::new();
        for action in list(actions)? {
            let [id, kind, grant] = list(action)? else {
                return None;
            };
            let id = digest(id)?;
            let kind = kind.as_str()?;
            let grant = grant.as_u64()?;
            if !matches!((kind, grant), ("pure" | "effect", 0) | ("read", 1..))
                || kinds.insert(id, kind).is_some()
            {
                return None;
            }
            choices.push((id, kind, grant));
        }
        let mut excluded = BTreeSet::new();
        let mut pending = None;
        for denial in list(attempts)? {
            let [id, reason] = list(denial)? else {
                return None;
            };
            let id = digest(id)?;
            let kind = *kinds.get(id)?;
            match reason.as_str()? {
                "uncertain" if kind == "effect" => {
                    pending.get_or_insert(id);
                }
                "failed" | "unsupported" => {}
                _ => return None,
            }
            excluded.insert(id);
        }

        if let Some(id) = pending {
            return Some(Self::Held(id.into()));
        }
        Some(Self::Options(
            choices
                .into_iter()
                .filter(|&(id, kind, _)| !excluded.contains(id) && kind != "effect")
                .map(|(id, _, grant)| (id.into(), grant))
                .collect(),
        ))
    }
    pub(crate) fn query(&self, grants: &Value, witness: bool) -> Option<Value> {
        let mut allowed = BTreeSet::new();
        for id in list(grants)? {
            if !allowed.insert(id.as_u64().filter(|&n| n != 0)?) {
                return None;
            }
        }

        let choices = match self {
            Self::Held(id) => return Some(json!(["hold", id.as_ref()])),
            Self::Options(options) => options,
        };
        let mut missing = None;
        for (id, grant) in choices {
            if *grant != 0 && !allowed.contains(grant) {
                missing.get_or_insert(*grant);
            } else {
                return Some(json!([
                    if witness { "available" } else { "next" },
                    id.as_ref()
                ]));
            }
        }
        Some(match (witness, missing) {
            (false, _) => json!(["stop", null]),
            (true, Some(id)) => json!(["need_read", id]),
            (true, None) => json!(["exhausted", null]),
        })
    }
}
fn transfer(
    base: &Value,
    old: &Value,
    live: &Value,
    requester: &Value,
    progress: &Value,
) -> Option<Value> {
    let [graph, subject, inputs] = list(base)? else {
        return None;
    };
    let intent = fingerprint(graph, subject, inputs)?;
    let [previous, owner, epoch, until] = list(old)? else {
        return None;
    };
    let [current, successor, fence, since, end] = list(live)? else {
        return None;
    };
    let [worker, ticket, now] = list(requester)? else {
        return None;
    };
    let [source, generation, trace] = list(progress)? else {
        return None;
    };
    let (previous, current, source) = (digest(previous)?, digest(current)?, digest(source)?);
    let (owner, successor, worker) = (word(owner)?, word(successor)?, word(worker)?);
    let (epoch, fence, ticket, generation) = (
        epoch.as_u64()?,
        fence.as_u64()?,
        ticket.as_u64()?,
        generation.as_u64()?,
    );
    let (until, since, end, now) = (
        until.as_u64()?,
        since.as_u64()?,
        end.as_u64()?,
        now.as_u64()?,
    );
    let mut graph = Graph::load(graph)?;
    graph.observe(trace)?;
    if intent != previous
        || intent != current
        || intent != source
        || owner == successor
        || worker != successor
        || epoch.checked_add(1) != Some(fence)
        || ticket != fence
        || generation != fence
        || since < until
        || !(since..end).contains(&now)
    {
        return Some(json!(["fenced", null]));
    }
    let (state, node) = graph.cut();
    Some(json!([state, node]))
}

fn parents(v: &Value, target: usize, edges: &mut usize) -> Option<BTreeSet<usize>> {
    let mut ids = BTreeSet::new();
    for item in list(v)? {
        let i = node(item)?;
        *edges += 1;
        if i >= target || !ids.insert(i) || *edges > 1024 {
            return None;
        }
    }
    Some(ids)
}

fn rebase(saved: &Value, live: &Value, nodes: &Value, patch: &Value) -> Option<Value> {
    let reason = refresh(saved, live)?;
    let mut edges = 0;
    let mut graph = Vec::new();
    for (i, n) in list(nodes)?.iter().enumerate() {
        let [version, deps] = list(n)? else {
            return None;
        };
        graph.push((digest(version)?, parents(deps, i, &mut edges)?));
    }
    let mut remaining = Vec::new();
    let mut stale = BTreeSet::new();
    let mut last = None;
    let mut checked = 0;
    for edit in list(patch)? {
        let [i, before, after, deps] = list(edit)? else {
            return None;
        };
        let i = node(i)?;
        let (before, after) = (digest(before)?, digest(after)?);
        let (version, parents) = graph.get(i)?;
        if before == after || last.is_some_and(|n| n >= i) {
            return None;
        }
        last = Some(i);
        let mut seen = BTreeSet::new();
        let mut valid = reason == "valid";
        for dep in list(deps)? {
            let [k, expected] = list(dep)? else {
                return None;
            };
            let k = node(k)?;
            checked += 1;
            if k >= i || !seen.insert(k) || checked > 1024 {
                return None;
            }
            valid &= digest(expected)? == graph[k].0 && !stale.contains(&k);
        }
        if !valid || &seen != parents || (*version != before && *version != after) {
            stale.insert(i);
        } else if *version == before {
            remaining.push(i);
            graph[i].0 = after;
        }
    }
    Some(json!([reason, remaining, stale]))
}

fn handoff(
    saved: &Value,
    live: &Value,
    prior: &Value,
    recipient: &Value,
    checkpoint: &Value,
) -> Option<Value> {
    let (reason, scope) = read_scope(saved, live, prior, recipient)?;
    let mut seen = BTreeSet::new();
    let mut allowed = Vec::new();
    for row in list(checkpoint)? {
        let [id, class, value] = list(row)? else {
            return None;
        };
        let id = id.as_u64().filter(|&v| v != 0)?;
        let value = digest(value)?;
        let class = class.as_str()?;
        if !seen.insert(id) || seen.len() > 32 || !matches!(class, "share" | "secret") {
            return None;
        }
        if class == "share" && scope.contains(&id) {
            allowed.push((id, value));
        }
    }
    Some(json!([reason, allowed]))
}

pub(super) fn decide(name: &str, args: &[&Value]) -> Option<Value> {
    match (name, args) {
        ("resume_branch" | "resume_stop", [actions, attempts, grants]) => {
            branch(actions, attempts, grants, name == "resume_stop")
        }
        ("resume_transfer", [base, old, live, requester, progress]) => {
            transfer(base, old, live, requester, progress)
        }
        ("resume_rebase", [saved, live, nodes, patch]) => rebase(saved, live, nodes, patch),
        ("resume_handoff", [saved, live, prior, recipient, checkpoint]) => {
            handoff(saved, live, prior, recipient, checkpoint)
        }
        _ => None,
    }
}
