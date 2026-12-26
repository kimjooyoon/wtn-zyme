use crate::{Graph, Result, Value};
use std::collections::BTreeSet;

impl Graph {
    pub fn obligations(&mut self, repo: &str) -> Result<()> {
        let manifest = format!("{repo}/ci/hooks.json");
        let Some(file) = self.files.get(&manifest) else {
            if self.files.contains_key(&format!("{repo}/ci/hook.sh")) {
                self.data.fault(&manifest, "required", "ci/hook.sh");
            }
            return Ok(());
        };
        let plan: Value = serde_json::from_str(&file.text)?;
        let mut pending = self
            .files
            .iter()
            .filter(|(key, f)| {
                key.starts_with(&format!("{repo}/proof/"))
                    && key.ends_with("/check.sh")
                    && f.text.contains("sh ci/hook.sh")
            })
            .map(|(key, _)| key.clone())
            .collect::<BTreeSet<_>>();
        for (key, v) in plan.as_object().ok_or("hooks")? {
            let script = format!("{repo}/{key}");
            if !pending.remove(&script) {
                self.data.fault(&script, "unused", &manifest);
            }
            let target = format!("{repo}/{}", v[0].as_str().ok_or("target")?);
            let selectors = v[1]
                .as_array()
                .filter(|v| !v.is_empty())
                .ok_or("selectors")?;
            self.data.link(&script, "via", &manifest);
            self.data.link(&script, "extracts", &target);
            for selector in selectors {
                let symbol = selector.as_str().ok_or("selector")?;
                let matching: Vec<_> = self
                    .data
                    .defs
                    .get(symbol)
                    .into_iter()
                    .flatten()
                    .filter(|(path, _, _)| path.starts_with(&format!("{repo}/src/")))
                    .collect();
                if matching.iter().filter(|(p, _, _)| p == &target).count() != 1 {
                    self.data.faults.insert((
                        script.clone(),
                        format!("missing:{symbol}"),
                        target.clone(),
                    ));
                    for (file, start, _) in matching {
                        self.data.unresolved.insert((
                            script.clone(),
                            format!("candidate:{symbol}"),
                            format!("{file}:{start}"),
                        ));
                    }
                }
            }
        }
        for key in pending {
            self.data.fault(&key, "missing", &manifest);
        }
        Ok(())
    }
    pub fn peers(&mut self, repo: &str) -> Result<()> {
        let manifest = format!("{repo}/ci/relations.json");
        let Some(file) = self.files.get(&manifest) else {
            return Ok(());
        };
        let plan: Value = serde_json::from_str(&file.text)?;
        for row in plan.as_array().ok_or("relations")? {
            let [source, kind, dest] = row.as_array().ok_or("relation")?.as_slice() else {
                return Err("edge".into());
            };
            let source = format!("{repo}#{}", source.as_str().ok_or("source")?);
            let kind = kind
                .as_str()
                .filter(|s| matches!(*s, "reads" | "models" | "compares" | "indexes"))
                .ok_or("kind")?;
            let dest = dest.as_str().filter(|s| s.contains('#')).ok_or("target")?;
            if !self.data.nodes.contains(&source) {
                self.data.fault(&manifest, "symbol", &source);
            }
            self.data.link(&source, kind, dest);
        }
        Ok(())
    }
}
