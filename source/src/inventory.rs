use crate::{BTreeMap, BTreeSet, Graph, Result, Value, json, plan};

#[derive(Default)]
pub struct Inventory {
    pub live: BTreeMap<String, String>,
    pub tools: BTreeSet<String>,
    pub tasks: BTreeMap<String, BTreeSet<String>>,
    pub historical: BTreeMap<String, String>,
    pub verified: BTreeSet<String>,
    pub observed: BTreeMap<String, Value>,
}

impl Graph {
    pub fn index_features(&mut self) -> Result<()> {
        let data = &mut self.data;
        std::mem::take(&mut data.registry).index(data)?;
        if let Some(source) = self.files.get("wtn-zyme/ci/source.json") {
            let pins: Value = serde_json::from_str(&source.text)?;
            for pin in pins.as_array().ok_or("source")? {
                let dir = pin[0].as_str().ok_or("slug")?;
                let origin = pin[1].as_str().ok_or("repo")?;
                if dir != origin && self.repos.contains_key(dir) {
                    let base = format!("{dir}#");
                    for id in data.nodes.clone() {
                        if let Some(name) = id.strip_prefix(&base) {
                            let owner = format!("{origin}#{name}");
                            if data.nodes.contains(&owner) {
                                data.link(&id, "historical", &owner);
                            } else {
                                data.link(&id, "historical", "wtn-zyme/ci/source.json");
                            }
                        }
                    }
                }
            }
        }
        if data.files.contains("wtn-zyme/source/src/inventory.rs") {
            let server = "wtn-zyme/source/src/tool.rs";
            if data
                .defs
                .get("serve")
                .is_some_and(|defs| defs.iter().any(|row| row.0 == server))
                && data.nodes.contains("wtn-zyme#source_graph")
            {
                data.link("wtn-zyme#source_graph", "mcp", server);
            }
            for (key, src) in [
                ("feature_index", "inventory"),
                ("feature_delta", "plan"),
                ("gate_review", "gate"),
            ] {
                let file = format!("wtn-zyme/source/src/{src}.rs");
                if data.files.contains(&file) {
                    let id = format!("wtn-zyme#{key}");
                    data.nodes.insert(id.clone());
                    data.link("wtn-zyme#source_graph", "offers", &id);
                    data.link(&id, "src", &file);
                    data.link(&id, "checked_by", "wtn-zyme/ci/source.sh");
                }
            }
        }
        self.inventory = Inventory::collect(self);
        if self.inventory.live.contains_key("wtn-zyme#feature_index") {
            plan::validate()?;
            let targets = plan::families();
            for step in &plan::STAGES {
                let node = step.node();
                self.data.nodes.insert(node.clone());
                self.data
                    .link(&node, "src", "wtn-zyme/source/src/plan/stages.rs");
                if step.id > 10 {
                    self.data
                        .link(&node, "after", &format!("plan/{}", step.id - 10));
                }
                for (&id, rel) in step
                    .features
                    .iter()
                    .map(|x| (x, "delivers"))
                    .chain(step.requires.iter().map(|x| (x, "depends")))
                {
                    let dest = if self.inventory.live.contains_key(id) {
                        id.to_owned()
                    } else if targets.contains(id) {
                        let planned = format!("pending:{id}");
                        self.data.nodes.insert(planned.clone());
                        planned
                    } else {
                        id.to_owned()
                    };
                    self.data.link(&node, rel, &dest);
                }
            }
            self.plan_nodes();
            self.delivery_edges();
        }
        Ok(())
    }
}

impl Inventory {
    pub fn inspection(&self, id: &str) -> Option<Value> {
        (self.tools.contains(id) && self.live.contains_key(id))
            .then(|| json!(["inspect", "zyme", inspection(id)]))
    }

    pub fn collect(g: &Graph) -> Self {
        let mut out = Self::default();
        for (a, r, b) in &g.data.edges {
            if let Some(kind) = r.strip_prefix("feature.") {
                if g.data.nodes.contains(b)
                    && !b.contains('/')
                    && b.split_once('#')
                        .is_some_and(|(repo, id)| g.repos.contains_key(repo) && !id.is_empty())
                {
                    out.live.insert(b.clone(), kind.into());
                    if a == "wtn-zyme#zyme" && b.starts_with("wtn-zyme#") {
                        out.tools.insert(b.clone());
                    }
                }
            } else if a
                .split_once('#')
                .is_some_and(|(repo, id)| g.repos.contains_key(repo) && !id.is_empty())
                && !a.contains('/')
                && g.data.nodes.contains(a)
                && g.data.files.contains(b)
                && matches!(r.as_str(), "mcp" | "src")
            {
                out.live.entry(a.clone()).or_insert_with(|| r.clone());
            }
        }
        for (a, r, b) in &g.data.edges {
            if matches!(r.as_str(), "task_name" | crate::relations::projection::EDGE)
                && out.tools.contains(a)
                && let Some(name) = b.strip_prefix("task/")
                && g.data.nodes.contains(b)
            {
                out.tasks.entry(name.into()).or_default().insert(a.clone());
            }
            if r == "historical" && out.live.remove(a).is_some() {
                out.historical.insert(a.clone(), b.clone());
            }
        }
        out
    }

    pub fn available(&self, id: &str) -> bool {
        self.live.contains_key(id)
            || (!self.verified.is_empty() && plan::family_done(id, |k| self.verified.contains(k)))
    }

    pub fn state(&self, id: &str) -> &'static str {
        if !self.live.contains_key(id) {
            "planned"
        } else if self.verified.contains(id) {
            "done"
        } else {
            "in_progress"
        }
    }

    pub fn backlog(&self) -> Vec<Value> {
        plan::catalog()
            .items
            .iter()
            .map(|(id, leaf)| leaf.row(id, self.state(id)))
            .collect()
    }

    pub fn counts(&self) -> Value {
        let planned = plan::targets();
        let remaining = planned
            .iter()
            .filter(|id| !self.live.contains_key(**id))
            .count();
        let done = self.verified.len();
        json!({"current":self.live.len(),"targets":planned.len(),"planned":remaining,
            "in_progress":planned.len()-remaining-done,"done":done,"remaining":planned.len()-done,
            "total":self.live.len()+remaining,"historical":self.historical.len(),
            "families":plan::families().len()})
    }

    pub fn totals(&self) -> BTreeMap<&str, [usize; 4]> {
        let mut rows = BTreeMap::new();
        for (col, ids) in [(0, self.live.keys()), (3, self.historical.keys())] {
            for id in ids {
                let slug = id.split_once('#').unwrap().0;
                rows.entry(slug).or_insert([0; 4])[col] += 1;
            }
        }
        for key in plan::targets() {
            let row = rows.entry(key.split_once('#').unwrap().0).or_default();
            row[1] += 1;
            row[2] += usize::from(!self.live.contains_key(key));
        }
        rows
    }

    pub fn query(&self, op: &str, key: &Value) -> Option<Vec<Value>> {
        let mut rows = Vec::new();
        match op {
            "counts" if key == "" => {
                rows.push(self.counts());
                rows.push(json!([
                    "repo",
                    "current",
                    "targets",
                    "planned",
                    "historical"
                ]));
                for (name, [a, b, c, d]) in self.totals() {
                    rows.push(json!([name, a, b, c, d]));
                }
            }
            "features" => {
                let prefix = key.as_str()?;
                let catalog = plan::catalog();
                for (id, kind) in self
                    .live
                    .range(prefix.to_string()..)
                    .take_while(|(id, _)| id.starts_with(prefix))
                {
                    rows.push(json!([id, kind, catalog.items.get(id).map(|l| l.stage)]));
                }
                for (id, owner) in &self.historical {
                    if id.starts_with(prefix) {
                        rows.push(json!([id, "historical", owner]));
                    }
                }
            }
            "plan" if key == "" => {
                for s in &plan::STAGES {
                    let (mut active, mut done, mut total) = (0, 0, 0);
                    for (id, leaf) in &plan::catalog().items {
                        if leaf.stage != s.id {
                            continue;
                        }
                        total += 1;
                        match self.state(id) {
                            "done" => done += 1,
                            "in_progress" => active += 1,
                            _ => (),
                        }
                    }
                    rows.push(json!([
                        s.id,
                        s.features[0],
                        active,
                        total,
                        done,
                        total - active - done
                    ]));
                }
            }
            "stage" => {
                let id = key.as_u64()?;
                let stage = plan::STAGES.iter().find(|s| s.id == id)?;
                rows.push(json!([id, stage.node(), stage.method]));
                for &feature in stage.features {
                    rows.push(json!(["delivers", feature, self.available(feature)]));
                }
                for &req in stage.requires {
                    rows.push(json!(["depends", req, self.available(req)]));
                }
                rows.extend(stage.checks.iter().map(|row| json!(row)));
            }
            _ => return None,
        }
        Some(rows)
    }
}

pub fn inspection(id: &str) -> Value {
    json!({"call":"find","args":["show",id],"tokens":768})
}
