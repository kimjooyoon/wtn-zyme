use crate::{BTreeSet, Graph, LIMIT, Result, Value, git, hash, json};
use std::io::{BufRead, Read};
mod api;
mod page;
pub fn line(input: &mut impl BufRead) -> Result<Option<Vec<u8>>> {
    let mut buf = Vec::new();
    if input.take(4097).read_until(b'\n', &mut buf)? == 0 {
        return Ok(None);
    }
    if buf.len() > 4096 {
        return Err("frame".into());
    }
    Ok(Some(buf))
}
impl Graph {
    pub fn impact(&self, changes: &BTreeSet<String>) -> BTreeSet<crate::Edge> {
        let mut hits = BTreeSet::new();
        let mut seen = changes.clone();
        let mut wave = changes.clone();
        while !wave.is_empty() {
            let mut next = BTreeSet::new();
            for (a, r, b) in &self.data.edges {
                if !wave.contains(b) {
                    continue;
                }
                hits.insert((a.clone(), r.clone(), b.clone()));
                if seen.insert(a.clone()) {
                    next.insert(a.clone());
                }
            }
            wave = next;
        }
        for (a, r, b) in &self.data.edges {
            if seen.contains(a) && matches!(r.as_str(), "test" | "checked_by" | "src" | "sha256") {
                hits.insert((a.clone(), r.clone(), b.clone()));
            }
        }
        hits
    }

    fn rows(&self, op: &str, key: &str) -> Option<Vec<Value>> {
        let data = &self.data;
        let mut rows = vec![];
        match op {
            "api" if key.is_empty() => rows.extend([
                json!(["lookup", "id|token|field", "current+target+historical"]),
                json!(["api", "name|terms|*", "no_dispatch"]),
                json!(["page", ["stamp", "n", "next", "rows"], "128..4096B"]),
            ]),
            "api" => {
                static ENTRIES: std::sync::OnceLock<Vec<(Value, String)>> =
                    std::sync::OnceLock::new();
                let entries = ENTRIES.get_or_init(api::catalog);
                if !key.is_ascii() || key.len() > 96 || key.bytes().any(|b| b.is_ascii_control()) {
                    return None;
                }
                let pattern = key.to_ascii_lowercase();
                let parts: Vec<_> = pattern.split_ascii_whitespace().collect();
                if parts.is_empty() || parts.len() > 8 {
                    return None;
                }
                for (value, index) in entries {
                    if key == "*" || parts.iter().all(|p| index.contains(p)) {
                        rows.push(value.clone());
                    }
                }
            }
            "repos" => {
                for (name, rev) in &self.repos {
                    rows.push(json!([name, rev]));
                }
            }
            "hold" => {
                for issue in &data.faults {
                    rows.push(json!(issue));
                }
            }
            "open" => {
                for issue in &data.unresolved {
                    rows.push(json!(issue));
                }
            }
            "changed" => {
                for key in &self.changed {
                    rows.push(json!([
                        key,
                        self.baseline.get(key),
                        self.files.get(key).map(|f| f.lines)
                    ]));
                }
            }
            "file" => {
                let f = self.files.get(key)?;
                let repo = key.split_once('/')?.0;
                rows.push(json!([
                    key,
                    self.repos[repo],
                    f.id,
                    f.lines,
                    f.bytes,
                    git::code(key)
                ]));
            }
            "large" => {
                for (p, f) in &self.files {
                    if f.lines > LIMIT
                        && git::code(p)
                        && (key.is_empty() || p.split_once('/')?.0 == key)
                    {
                        rows.push(json!([p, f.lines, f.bytes]));
                    }
                }
                rows.sort_by_key(|v| std::cmp::Reverse(v[1].as_u64()));
            }
            "where" => {
                for hit in data.defs.get(key)? {
                    rows.push(json!(hit));
                }
            }
            "links" | "impact" => {
                if !data.nodes.contains(key)
                    && !self.files.contains_key(key)
                    && !self.changed.contains(key)
                {
                    return None;
                }
                if op == "links" {
                    for edge in &data.edges {
                        if edge.0 == key || edge.2 == key {
                            rows.push(json!(edge));
                        }
                    }
                } else {
                    for edge in self.impact(&BTreeSet::from([key.to_string()])) {
                        rows.push(json!(edge));
                    }
                }
            }
            "copies" => {
                for (pin, hits) in &data.dupes {
                    if key.is_empty() || hits.iter().any(|hit| hit.0 == key) {
                        for hit in hits {
                            rows.push(json!([pin, hit]));
                        }
                    }
                }
            }
            _ => return None,
        }
        Some(rows)
    }

    fn route(&self, key: &Value) -> Option<Vec<Value>> {
        use std::collections::{BTreeMap, VecDeque};
        let [from, to] = key.as_array()?.as_slice() else {
            return None;
        };
        let (from, to) = (from.as_str()?, to.as_str()?);
        let mut queue = VecDeque::from([from]);
        let mut seen = BTreeSet::from([from]);
        let mut parents = BTreeMap::new();
        while let Some(node) = queue.pop_front() {
            if node == to {
                if !self.data.files.contains(node) && !self.data.nodes.contains(node) {
                    return None;
                }
                let mut path = vec![];
                let mut current = node;
                while current != from {
                    let edge: &crate::Edge = parents.get(current).copied()?;
                    path.push(json!(edge));
                    current = &edge.0;
                }
                path.reverse();
                return Some(path);
            }
            for edge in self
                .data
                .edges
                .range((node.to_string(), String::new(), String::new())..)
                .take_while(|e| e.0 == node)
            {
                if seen.insert(&edge.2) {
                    parents.insert(edge.2.as_str(), edge);
                    queue.push_back(&edge.2);
                }
            }
        }
        None
    }

    fn slice(&self, key: &Value) -> Option<Vec<Value>> {
        let [file, lo, hi] = key.as_array()?.as_slice() else {
            return None;
        };
        let (file, lo, hi) = (file.as_str()?, lo.as_u64()? as usize, hi.as_u64()? as usize);
        let f = self.files.get(file)?;
        if f.text.is_empty()
            || !git::code(file)
            || lo == 0
            || hi < lo
            || hi > f.lines
            || hi - lo >= LIMIT
        {
            return None;
        }
        Some(
            f.text
                .lines()
                .enumerate()
                .take(hi)
                .skip(lo - 1)
                .map(|(i, line)| json!([i + 1, line]))
                .collect(),
        )
    }

    pub fn ask(&self, v: &Value) -> Option<Value> {
        self.ask_bound(v, None)
    }

    pub(crate) fn ask_bound(
        &self,
        v: &Value,
        bound: Option<&crate::advance::repeat::execute::Bound<'_>>,
    ) -> Option<Value> {
        let fields = v.as_array()?;
        let op = fields.first()?.as_str()?;
        let empty = json!("");
        let key = fields.get(1).filter(|k| !k.is_null()).unwrap_or(&empty);
        if fields.len() > 4 {
            return None;
        }
        let cap = fields.get(2).map_or(Some(768), Value::as_u64)? as usize;
        if !(128..=4096).contains(&cap) {
            return None;
        }
        let domain = if op == "api" { "api/11" } else { op };
        let epoch = self.replica.as_ref().map_or(&self.epoch, |r| &r.epoch);
        let reply = bound.filter(|_| {
            op == "work"
                && key[0] == "replicate"
                && key[1] == "reply"
                && key.as_array().is_some_and(|a| a.len() != 3)
        });
        let epoch = reply.map_or(epoch.as_str(), |b| b.pin());
        let mut stamp = hash(format!("{epoch}\0{domain}\0{key}").as_bytes());
        stamp.truncate(32);
        let start = if let Some(cursor) = fields.get(3) {
            if cursor.as_array()?.len() != 2 || cursor[0] != stamp {
                return None;
            }
            usize::try_from(cursor[1].as_u64()?).ok()?
        } else {
            0
        };
        if let Some(b) = reply {
            let args = key.as_array()?.get(2..)?;
            if args.is_empty() {
                return page::emit(stamp, start, b.header(), cap);
            }
            if fields.len() != 3 && fields.len() != 2 {
                return None;
            }
            let overhead = b"[\"\",1,null,[]]".len() + stamp.len();
            return match b.select(args, cap.checked_sub(overhead)?)? {
                Ok(v) => page::emit(stamp, 0, vec![v], cap),
                Err(n) if n + overhead <= 4096 => Some(json!([-1, 4, n + overhead])),
                Err(_) => page::emit(stamp, 0, vec![json!(["hold", "host_only", 0])], cap),
            };
        }
        let rows = match op {
            "features" | "counts" | "plan" | "stage" => self.inventory.query(op, key)?,
            "roadmap" | "goals" | "choose" | "why" | "metric" | "spec" | "feature" | "probe"
            | "example" | "milestones" | "criteria" | "samples" | "worth" | "lookup"
            | "forecast" => self.roadmap(op, key)?,
            "batch" => self.batch_rows(key)?,
            "preview" => self.preview(key)?,
            "work" => self.work_rows(key)?,
            "outcomes" | "outcome" | "next" | "checkpoint" => self.outcomes(op, key)?,
            "find" | "terms" => self.find_plan(op, key)?,
            "cases" => self.cases(key)?,
            "route" => self.route(key)?,
            "slice" => self.slice(key)?,
            _ => self.rows(op, key.as_str()?)?,
        };
        page::emit(stamp, start, rows, cap)
    }
}
