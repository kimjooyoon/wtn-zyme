use crate::{Data, Graph, Result, Value};
use std::collections::{BTreeMap, BTreeSet};
use wtn_zyme::Agent;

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
        for (key, kind) in Agent::source_features().map_err(|_| "inventory")? {
            let id = resource(key);
            self.data.nodes.insert(id.clone());
            self.data
                .link(&resource("zyme"), &format!("feature.{kind}"), &id);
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
        Ok(())
    }

    fn crates(&mut self) -> Result<()> {
        let mut pins = BTreeMap::new();
        for (file, body) in &self.files {
            if !file.ends_with("Cargo.lock") {
                continue;
            }
            for line in body.text.lines() {
                if let Some(s) = line.strip_prefix("source = \"git+https://github.com/kimjooyoon/")
                    && let Some((slug, pin)) = s.trim_end_matches('"').rsplit_once('#')
                {
                    let peer = slug.split('?').next().unwrap().trim_end_matches(".git");
                    pins.insert((file.to_string(), peer.to_string()), pin.to_string());
                }
            }
        }
        for ((from, peer), pin) in pins {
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
