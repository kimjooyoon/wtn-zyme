mod guard;
mod show;
use super::*;
use crate::agent::context::tasks::tool_links;

const MODES: [&str; 8] = [
    "search",
    "show",
    "edges",
    "why",
    "list",
    "path",
    "direction",
    "relations",
];

fn menu() -> Vec<Value> {
    vec![
        json!({"call":"find","args":[6]}),
        json!([0, "search", "term"]),
        json!([1, "show", "id|key"]),
        json!([2, "edges", "id", "-?rel|*", "1..4"]),
        json!([3, "why", "id"]),
        json!([4, "list", "kind|*", "state|*?"]),
        json!([5, "path", "src", "dst"]),
        json!([6, "direction"]),
        json!([7, "relations"]),
        json!([8, "guard", "key", "state", "src", "rel", "dst"]),
        json!([9, "match", "key|dag"]),
    ]
}

impl Graph {
    fn search(&self, term: &str) -> R<Vec<Id>> {
        if term.len() > 96 || !term.is_ascii() || term.as_bytes().iter().any(u8::is_ascii_control) {
            return Err((27, 1));
        }
        if term.contains('#') {
            return Ok(self.exact_key(term).into_iter().collect());
        }
        let term = term.trim_ascii();
        if let Some(&id) = self.names.get(term) {
            return Ok(vec![id]);
        }
        let mut lower = [0u8; 96];
        let term = if term.as_bytes().iter().any(u8::is_ascii_uppercase) {
            let bytes = &mut lower[..term.len()];
            bytes.copy_from_slice(term.as_bytes());
            bytes.make_ascii_lowercase();
            let word = std::str::from_utf8(bytes).unwrap();
            if let Some(&id) = self.names.get(word) {
                return Ok(vec![id]);
            }
            word
        } else {
            term
        };
        let mut words = [""; 8];
        let mut count = 0;
        for s in term.split([' ', '_', '-']).filter(|s| !s.is_empty()) {
            *words.get_mut(count).ok_or((27, 1))? = s;
            count += 1;
        }
        if count == 0 {
            return Err((27, 1));
        }
        let parts = &words[..count];
        let mut hits = vec![];
        for (&id, n) in &self.nodes {
            if n.kind == Check {
                continue;
            }
            let score = if n.tags.split_ascii_whitespace().any(|tag| tag == term) {
                0
            } else if n.key.starts_with(term) {
                1
            } else if parts
                .iter()
                .all(|s| n.key.contains(s) || n.tags.contains(s))
            {
                2
            } else {
                continue;
            };
            hits.push((score, id));
        }
        hits.sort_unstable();
        Ok(hits.into_iter().map(|(_, id)| id).collect())
    }

    fn resolve(&self, term: &Value) -> R<Vec<Id>> {
        if let Some(s) = term.as_str() {
            return self.search(s);
        }
        let id = term
            .as_u64()
            .and_then(|v| Id::try_from(v).ok())
            .ok_or((27, 1))?;
        Ok(self
            .nodes
            .contains_key(&id)
            .then_some(id)
            .into_iter()
            .collect())
    }

    fn row(&self, agent: Scope, id: Id) -> Value {
        let n = &self.nodes[&id];
        json!([id, n.key, n.state(agent), n.kind.key()])
    }

    fn results(&self, agent: Scope, ids: &[Id]) -> Vec<Value> {
        if ids.is_empty() {
            return vec![json!([0, "unknown"])];
        }
        ids.iter().map(|&id| self.row(agent, id)).collect()
    }

    fn edge(&self, id: Id, rel: Relation, to: Id) -> Value {
        json!([id, rel.key(), to, self.nodes[&to].key])
    }

    fn why(&self, agent: Scope, id: Id) -> Vec<Value> {
        let mut result = vec![self.row(agent, id)];
        let n = &self.nodes[&id];
        let mut checks = BTreeSet::new();
        for &(r, t) in &n.out {
            if matches!(
                r,
                Because
                    | Alternative
                    | Requires
                    | Uses
                    | Prioritizes
                    | Targets
                    | Prefers
                    | Fallback
                    | MeasuredBy
                    | ConsumedBy
                    | ComparedAt
                    | CheckedBy
            ) {
                result.push(self.edge(id, r, t));
                if r == CheckedBy {
                    checks.insert(t);
                }
            }
        }
        for &(r, t) in &n.out {
            if matches!(r, Because | Requires) {
                for &(e, k) in &self.nodes[&t].out {
                    if e == CheckedBy && checks.insert(k) {
                        result.push(self.edge(t, e, k))
                    }
                }
            }
        }
        if result.len() == 1 {
            for &(rel, from) in &n.back {
                if matches!(rel, Uses | Requires | Alternative | Offers | CheckedBy) && from != 1 {
                    result.push(json!([
                        id,
                        format!("-{}", rel.key()),
                        from,
                        self.nodes[&from].key
                    ]))
                }
            }
        }
        if result.len() == 1 {
            result.push(json!([id, "reason_unknown"]))
        }
        result
    }

    fn edges(&self, start: Id, filter: &str, depth: u64) -> R<Vec<Value>> {
        let (reverse, key) = match filter.strip_prefix('-') {
            Some(k) => (true, k),
            None => (false, filter),
        };
        if !(1..=4).contains(&depth)
            || (key != "*" && !Relation::ALL.iter().any(|r| r.key() == key))
        {
            return Err((27, 2));
        }
        let mut seen = BTreeSet::from([start]);
        let mut todo = VecDeque::from([(start, 0)]);
        let mut out = vec![];
        while let Some((id, d)) = todo.pop_front() {
            let n = &self.nodes[&id];
            for &(rel, to) in if reverse { &n.back } else { &n.out } {
                if key != "*" && key != rel.key() {
                    continue;
                }
                if reverse {
                    out.push(json!([
                        id,
                        format!("-{}", rel.key()),
                        to,
                        self.nodes[&to].key
                    ]))
                } else {
                    out.push(self.edge(id, rel, to))
                }
                if d + 1 < depth && seen.insert(to) {
                    todo.push_back((to, d + 1))
                }
            }
        }
        Ok(out)
    }

    fn path(&self, agent: Scope, src: Id, dst: Id) -> Vec<Value> {
        let mut back = BTreeMap::new();
        let mut todo = VecDeque::from([src]);
        while let Some(id) = todo.pop_front() {
            if id == dst {
                let mut next = dst;
                let mut path = vec![];
                while next != src {
                    let (from, rel) = back[&next];
                    path.push(self.edge(from, rel, next));
                    next = from;
                }
                path.push(self.row(agent, src));
                path.reverse();
                return path;
            }
            for &(rel, to) in &self.nodes[&id].out {
                if to != src
                    && let std::collections::btree_map::Entry::Vacant(v) = back.entry(to)
                {
                    v.insert((id, rel));
                    todo.push_back(to)
                }
            }
        }
        vec![json!([0, "unreachable", src, dst])]
    }
}

fn state_key(state: &str) -> bool {
    matches!(
        state,
        "available"
            | "needs_program"
            | "needs_examples"
            | "needs_17"
            | "needs_14_or_15"
            | "needs_profile"
            | "needs_bridge"
            | "goal"
            | "external"
            | "excluded"
            | "defined"
    )
}

pub(in super::super) fn fallback(term: &str) -> R<Vec<Value>> {
    let graph = Graph::get()?;
    let ids = match graph.search(term) {
        Ok(ids) => ids,
        Err((27, _)) => return Ok(vec![]),
        Err(err) => return Err(err),
    };
    Ok(ids
        .into_iter()
        .map(|id| json!({"call":"find","args":[1,graph.nodes[&id].key]}))
        .collect())
}

pub(in super::super) fn shorthand(agent: Scope, q: &str) -> R<Vec<Value>> {
    if q.is_empty() {
        return ask(agent, &[]);
    }
    if let Some(s) = q.strip_prefix('?') {
        return ask(agent, &[json!(3), json!(s)]);
    }
    let g = Graph::get()?;
    let hits = g.search(q)?;
    let mut rows = g.results(agent, &hits);
    if !q.contains('#')
        && !matches!(&hits[..], [i] if g.nodes[i].key.eq_ignore_ascii_case(q.trim_ascii()))
    {
        let id = g.id("tool_match")?;
        let links = tool_links(id, &json!(q), true)?;
        if !links.is_empty() {
            if hits.is_empty() {
                rows[0] = g.row(agent, id);
            }
            rows.splice(1..1, links);
        }
    }
    Ok(rows)
}

pub(in super::super) fn ask(agent: Scope, args: &[Value]) -> R<Vec<Value>> {
    let g = Graph::get()?;
    let Some((mode, tail)) = args.split_first() else {
        return Ok(menu());
    };
    if mode == 8 || mode == "guard" {
        return g.guard(agent, tail);
    }
    if mode == 9 || mode == "match" {
        let [value] = tail else {
            return Err((27, 1));
        };
        let rows = tool_links(g.id("tool_match")?, value, false)?;
        return Ok(if rows.is_empty() {
            vec![json!([0, "unknown"])]
        } else {
            rows
        });
    }
    if args.len() > 4
        || args
            .iter()
            .any(|v| !v.is_u64() && v.as_str().is_none_or(|s| s.len() > 96))
    {
        return Err((27, 0));
    }
    if let [Value::String(s)] = args {
        if let Some(term) = s.strip_prefix('?') {
            return shorthand(agent, term);
        }
        if !matches!(s.as_str(), "direction" | "relations") {
            return Ok(g.results(agent, &g.search(s)?));
        }
    }
    let code = mode
        .as_u64()
        .or_else(|| MODES.iter().position(|&s| s == mode).map(|i| i as u64))
        .ok_or((27, 0))?;
    fn string(v: &Value) -> R<&str> {
        v.as_str().ok_or((27, 1))
    }
    match (code, tail) {
        (6, []) => Ok(g.why(agent, g.id("zyme")?)),
        (7, []) => Ok(Relation::ALL.iter().map(|r| json!(r.key())).collect()),
        (4, [kind, rest @ ..]) if rest.len() <= 1 => {
            let kind = string(kind)?;
            let state = rest.first().map(string).transpose()?.unwrap_or("*");
            if kind != "*" && !g.nodes.values().any(|n| n.kind.key() == kind) {
                return Err((27, 1));
            }
            if state != "*" && !state_key(state) {
                return Err((27, 2));
            }
            Ok(g.nodes
                .iter()
                .filter(|(_, n)| {
                    (kind == "*" || kind == n.kind.key())
                        && (state == "*" || state == n.state(agent))
                })
                .map(|(&id, _)| g.row(agent, id))
                .collect())
        }
        (0 | 1 | 3, [_]) | (2, [_] | [_, _] | [_, _, _]) | (5, [_, _]) => {
            let hits = g.resolve(&tail[0])?;
            let [id] = *hits.as_slice() else {
                return Ok(g.results(agent, &hits));
            };
            Ok(match code {
                0 => g.results(agent, &hits),
                1 => g.show(agent, id),
                2 => g.edges(
                    id,
                    tail.get(1).map(string).transpose()?.unwrap_or("*"),
                    match tail.get(2) {
                        None => 1,
                        Some(Value::String(s)) if s.len() == 1 => s.parse().map_err(|_| (27, 3))?,
                        Some(v) => v.as_u64().ok_or((27, 3))?,
                    },
                )?,
                3 => g.why(agent, id),
                5 => {
                    let dest = g.resolve(&tail[1])?;
                    let [to] = *dest.as_slice() else {
                        return Ok(g.results(agent, &dest));
                    };
                    g.path(agent, id, to)
                }
                _ => unreachable!(),
            })
        }
        _ => Err((27, 0)),
    }
}
