use crate::{Data, Graph, Result, Value, json};
use std::collections::BTreeSet;
use wtn_zyme::Agent;
pub(crate) mod projection;

fn list(v: &Value) -> Result<impl Iterator<Item = &str>> {
    let rows = if v.is_null() {
        &[][..]
    } else {
        v.as_array().ok_or("array")?.as_slice()
    };
    if rows.iter().any(|v| !v.is_string()) {
        return Err("string".into());
    }
    Ok(rows.iter().map(|v| v.as_str().unwrap()))
}

impl Data {
    pub fn link(&mut self, src: &str, kind: &str, dst: &str) {
        self.edges.insert((src.into(), kind.into(), dst.into()));
    }
    pub fn fault(&mut self, src: &str, kind: &str, dst: &str) {
        self.faults.insert((src.into(), kind.into(), dst.into()));
    }
}

impl Graph {
    fn formal(&mut self, repo: &str, map: &Value) -> Result<()> {
        let nodes = map["nodes"].as_array().ok_or("graph")?;
        for item in nodes {
            let id = format!("{repo}#{}", item["id"].as_str().ok_or("id")?);
            if !self.data.nodes.insert(id.clone()) {
                return Err("node".into());
            }
            for k in ["src", "test"] {
                for definition in list(&item[k])? {
                    let (path, needle) = definition.split_once('#').unwrap_or((definition, ""));
                    let dest = format!("{repo}/{path}");
                    self.data.link(&id, k, &dest);
                    if !needle.is_empty() {
                        let hits = self
                            .files
                            .get(&dest)
                            .into_iter()
                            .flat_map(|f| f.text.lines().enumerate())
                            .filter(|(_, l)| l.contains(needle))
                            .map(|(i, _)| i + 1)
                            .collect::<Vec<_>>();
                        if hits.is_empty() {
                            self.data.fault(&id, "anchor", &format!("{dest}#{needle}"));
                        }
                        for line in hits {
                            self.data.defs.entry(id.clone()).or_default().insert((
                                dest.clone(),
                                line,
                                line,
                            ));
                        }
                    }
                }
            }
            for id2 in list(&item["in"])? {
                self.data.link(&id, "in", &format!("{repo}#{id2}"));
            }
            for need in list(&item["uses"])? {
                let (peer, feature) = need.split_once('/').ok_or("uses")?;
                self.data.link(&id, "uses", &format!("{peer}#{feature}"));
            }
            if let (Some(path), Some(pin)) = (
                item["example"]["file"].as_str(),
                item["example"]["sha256"].as_str(),
            ) {
                let dest = format!("{repo}/{path}");
                self.data.link(&id, "sha256", &dest);
                if self
                    .files
                    .get(&dest)
                    .is_none_or(|f| crate::hash(f.text.as_bytes()) != pin)
                {
                    self.data.fault(&id, "sha256", &dest);
                }
            }
        }
        Ok(())
    }

    fn zyme(&mut self, repo: &str) -> Result<()> {
        let resource = |name: &str| {
            if name.contains('/') && name.contains('.') {
                format!("{repo}/{name}")
            } else {
                format!("{repo}#{name}")
            }
        };
        for (a, r, b) in Agent::source_relations().map_err(|_| "capability")? {
            let (start, end) = (resource(a), resource(b));
            for n in [&start, &end] {
                if n.contains('#') {
                    self.data.nodes.insert(n.clone());
                }
            }
            self.data.link(&start, r, &end);
        }
        let mut inspector = Agent::open(None).map_err(|_| "inspection")?;
        for (key, kind) in Agent::source_features().map_err(|_| "inventory")? {
            let id = resource(key);
            if repo == "wtn-zyme"
                && let Some(task) = inspect(&mut inspector, &id, key, kind)?
            {
                self.data.nodes.insert(task.clone());
                let relation = projection::relation(&id, &task)?;
                if relation == projection::EDGE {
                    for file in [
                        "relations/projection",
                        "relations",
                        "inventory",
                        "plan/preview",
                    ] {
                        self.data
                            .link(&id, "checked_by", &format!("{repo}/source/src/{file}.rs"));
                    }
                }
                self.data.link(&id, relation, &task);
            }
            self.data.nodes.insert(id.clone());
            self.data
                .link(&resource("zyme"), &format!("feature.{kind}"), &id);
        }
        if repo == "wtn-zyme" {
            projection::verify(&self.data)?;
        }
        let file = format!("{repo}/src/checks/graph.json");
        let spec: Value = serde_json::from_str(&self.files.get(&file).ok_or("queue")?.text)?;
        let suites: BTreeSet<_> = list(&spec["classes"][0][2])?
            .map(|s| format!("{repo}/tests/{s}.rs"))
            .collect();
        for suite in &suites {
            self.data.link(&file, "queues", suite);
        }
        let prefix = format!("{repo}/tests/");
        for path in self.files.keys() {
            if let Some(name) = path.strip_prefix(&prefix)
                && !name.contains('/')
                && name.ends_with(".rs")
                && !suites.contains(path)
            {
                self.data.fault(path, "unregistered", &file);
            }
        }
        let reads = format!("{repo}/ci/reads.json");
        let plan: Value = serde_json::from_str(&self.files.get(&reads).ok_or("reads")?.text)?;
        for item in list(&plan)? {
            self.data
                .link(&reads, "compiles", &format!("{repo}/{item}"));
        }
        let checker = format!("{repo}/src/author/store/inputs.rs");
        if self.files.contains_key(&checker) {
            if !list(&plan)?.any(|path| path == "src/author/store/inputs.rs") {
                self.data.fault(&reads, "missing:compiles", &checker);
            }
            for (path, relation) in [
                ("author.sh", "executes"),
                ("queue.sh", "executes"),
                ("trial-bundle.sh", "executes"),
                ("trial-reads.json", "checked_by"),
            ] {
                let from = format!("{repo}/ci/{path}");
                self.data.link(&from, relation, &checker);
                if !self.files.contains_key(&from) {
                    self.data.fault(&from, relation, &checker);
                }
            }
            self.data.link(
                &checker,
                "checked_by",
                &format!("{repo}/tests/checks/author.rs"),
            );
        }
        self.host_policy(repo)?;
        Ok(())
    }

    fn host_policy(&mut self, repo: &str) -> Result<()> {
        let policy = format!("{repo}/ci/cost.json");
        let entry = format!("{repo}/ci/route/main.rs");
        if !self.files.contains_key(&entry) {
            return Ok(());
        }
        let data: Value =
            serde_json::from_str(&self.files.get(&policy).ok_or("host_policy")?.text)?;
        let selector = list(&data["routing"]["auto"]["selector"])?.collect::<Vec<_>>();
        if selector != ["ci/route.sh", "ci/route/main.rs"] {
            self.data.fault(&policy, "selector", &entry);
        }
        let start = format!("{repo}/ci/route.sh");
        self.data
            .link(&format!("{repo}#actions"), "host_policy", &policy);
        self.data.link(&policy, "executes", &start);
        self.data.link(&start, "executes", &entry);
        self.data
            .link(&entry, "checked_by", &format!("{repo}/ci/route_test.sh"));
        let trace = format!("{repo}/source/src/native/cost.rs");
        if self.files.contains_key(&trace) {
            for script in ["queue", "test"] {
                self.data
                    .link(&format!("{repo}/ci/{script}.sh"), "executes", &trace);
            }
            for script in ["observe", "summary", "refs", "route_test"] {
                self.data
                    .link(&trace, "executes", &format!("{repo}/ci/{script}.sh"));
            }
            self.data.link(
                &trace,
                "checked_by",
                &format!("{repo}/source/src/native/cost/tests.rs"),
            );
        }
        for (file, body) in self
            .files
            .range(format!("{repo}/.github/workflows/")..)
            .take_while(|(k, _)| k.starts_with(&format!("{repo}/.github/workflows/")))
        {
            if body.text.contains("sh ci/route.sh") {
                self.data.link(file, "host_selector", &start);
            }
        }
        Ok(())
    }

    fn crates(&mut self) -> Result<()> {
        let mut pins = BTreeSet::new();
        for (file, body) in &self.files {
            if !file.ends_with("Cargo.lock") {
                continue;
            }
            for line in body.text.lines() {
                if let Some(s) = line.strip_prefix("source = \"git+https://github.com/kimjooyoon/")
                    && let Some((slug, pin)) = s.trim_end_matches('"').rsplit_once('#')
                {
                    let peer = slug.split('?').next().unwrap().trim_end_matches(".git");
                    pins.insert((file.to_string(), peer.to_string(), pin.to_string()));
                }
            }
        }
        for (from, peer, pin) in pins {
            self.data.link(&from, "pins", &format!("{peer}@{pin}"));
            if let Some(rev) = self.repos.get(&peer)
                && *rev != pin
            {
                self.data
                    .unresolved
                    .insert((from, "revision".into(), format!("{peer}@{pin}")));
            }
        }
        Ok(())
    }

    pub fn connect(&mut self) -> Result<()> {
        self.data.files = self.files.keys().cloned().collect();
        for (file, body) in &self.files {
            if file.ends_with("attacks.txt") {
                crate::probes::index(&mut self.data, &self.files, file, &body.text)?;
            }
            if file.ends_with(".rs") {
                crate::syntax::scan(&mut self.data, file, &body.text);
            }
            if file.ends_with(".lean") {
                for name in body.text.lines().filter_map(|l| l.strip_prefix("import ")) {
                    let dir = file.rsplit_once('/').unwrap().0;
                    let target = format!("{dir}/{}.lean", name.replace('.', "/"));
                    if self.files.contains_key(&target) {
                        self.data.link(file, "import", &target);
                    }
                }
            }
        }
        for repo in self.repos.keys().cloned().collect::<Vec<_>>() {
            if let Some(f) = self.files.get(&format!("{repo}/spec/graph.json")) {
                self.formal(&repo, &serde_json::from_str(&f.text)?)?;
            }
            if self
                .files
                .contains_key(&format!("{repo}/src/checks/graph.json"))
            {
                self.zyme(&repo)?;
                self.staged_inputs(&repo)?;
                self.obligations(&repo)?;
                self.order_inputs(&repo)?;
                self.peers(&repo)?;
            }
        }
        self.index_features()?;
        self.crates()?;
        for (src, r, dst) in &self.data.edges {
            if self.data.nodes.contains(dst) || self.data.files.contains(dst) || r == "pins" {
                continue;
            }
            let repo = dst.split(['#', '/']).next().unwrap();
            let log = if self.repos.contains_key(repo)
                && (dst.contains('#') || crate::git::tracked(dst))
            {
                &mut self.data.faults
            } else {
                &mut self.data.unresolved
            };
            log.insert((src.clone(), r.clone(), dst.clone()));
        }
        self.data.dupes.retain(|_, v| v.len() > 1);
        Ok(())
    }
}

fn inspect(agent: &mut Agent, id: &str, key: &str, kind: &str) -> Result<Option<String>> {
    let mut request = crate::inventory::inspection(id);
    request["remaining"] = json!(4096);
    let page = agent.tool(&request);
    let rows = &page["data"];
    if rows[0][1] != key || rows[0][3] != kind {
        return Err(format!("unresolved {id}").into());
    }
    let spec = &rows[1];
    if spec["call"] != "task" || spec["args"][0] != "run" {
        return Ok(None);
    }
    let name = spec["args"][1].as_str().ok_or("task")?;
    let fields = spec["args"][2].as_array().ok_or("arguments")?;
    if !page["next"].is_null()
        || name.is_empty()
        || name.len() > 96
        || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        || spec["authority"] != "none"
        || spec["dispatch"] != false
        || spec["retry"] != false
    {
        return Err("task scope".into());
    }
    let plan =
        agent.tool(&json!({"call":"task","args":["needs",name],"tokens":2048,"remaining":4096}));
    let parts = plan["data"].as_array().ok_or("needs")?;
    if parts.len() != fields.len() + 1
        || parts[0][0] != "plan"
        || parts[0][3] != "pure"
        || !plan["next"].is_null()
        || parts[1..]
            .iter()
            .enumerate()
            .any(|(i, r)| r[0] != "require" || r[1] != i || r[2] != fields[i])
    {
        return Err("task signature".into());
    }
    Ok(Some(format!("task/{name}")))
}
