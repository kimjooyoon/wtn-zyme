use crate::{Graph, Result};
use std::collections::BTreeSet;
#[path = "../../examples/blood/live/pair/outputs.rs"]
mod outputs;

fn declares(body: &str, dest: &str) -> bool {
    let out = format!("$out/{dest}");
    let (parent, leaf) = out.rsplit_once('/').unwrap();
    body.replace("\\\n", " ").lines().any(|line| {
        let mut tokens = line
            .split_ascii_whitespace()
            .map(|t| t.trim_matches('"'))
            .collect::<Vec<_>>();
        let Some(target) = tokens.pop() else {
            return false;
        };
        let cp = tokens.first() == Some(&"cp");
        if target == out {
            return cp || tokens.last() == Some(&">");
        }
        cp && target.strip_suffix('/') == Some(parent)
            && tokens
                .iter()
                .skip(1)
                .any(|s| s.rsplit('/').next() == Some(leaf))
    })
}

impl Graph {
    fn native_outputs(&mut self, repo: &str) -> Result<BTreeSet<(String, String)>> {
        let mut declared = BTreeSet::new();
        for item in wtn_zyme::blood_live::CAPTURES {
            let Some(files) = outputs::outputs(item.scope) else {
                continue;
            };
            let script = format!("{repo}/{}", item.script);
            let command = format!("set -eu\nexec sh ci/blood/live.sh {} \"$@\"\n", item.scope);
            if self.files.get(&script).is_none_or(|f| f.text != command) {
                continue;
            }
            let module = format!("{repo}/examples/blood/live/pair/outputs.rs");
            if self
                .files
                .get(&module)
                .is_none_or(|f| f.text != include_str!("../../examples/blood/live/pair/outputs.rs"))
            {
                self.data.fault(&script, "staging_plan", &module);
                continue;
            }
            self.data.link(&script, "via", &module);
            for path in [
                "ci/blood/live.sh",
                "ci/proof-build.sh",
                "examples/blood/live/pair/inputs.rs",
            ] {
                self.data.link(&script, "via", &format!("{repo}/{path}"));
            }
            for file in files {
                let dest = format!("{repo}/proof/induction/{}", file.dest);
                let sources: Vec<_> = file.sources.iter().map(|s| format!("{repo}/{s}")).collect();
                if file.op == outputs::Op::Copy && sources.len() == 1 && sources[0] == dest {
                    self.data.link(&script, "stages", &dest);
                    continue;
                }
                if self.files.contains_key(&dest) || !declared.insert((script.clone(), file.dest)) {
                    self.data.fault(&script, "duplicate_output", &dest);
                    continue;
                }
                self.data.nodes.insert(dest.clone());
                self.data.link(&script, "declares_output", &dest);
                for source in sources {
                    if !self.files.contains_key(&source) && !self.data.nodes.contains(&source) {
                        self.data.fault(&dest, "missing_input", &source);
                    }
                    self.data.link(
                        &dest,
                        if file.op == outputs::Op::Copy {
                            "copied_from"
                        } else {
                            "derived_from"
                        },
                        &source,
                    );
                }
            }
        }
        Ok(declared)
    }

    pub fn staged_inputs(&mut self, repo: &str) -> Result<()> {
        let dir = format!("{repo}/proof/induction");
        let native = self.native_outputs(repo)?;
        let mut recipes = BTreeSet::new();
        for (src, rel, dst) in &self.data.edges {
            if !src.starts_with(&dir)
                || self.files.contains_key(dst)
                || !matches!(
                    rel.as_str(),
                    "path" | "include" | "include_str" | "include_bytes"
                )
            {
                continue;
            }
            let folder = src.rsplit_once('/').ok_or("folder")?.0;
            let script = format!("{folder}/check.sh");
            let Some(relative) = dst.strip_prefix(&format!("{dir}/")) else {
                continue;
            };
            let Some(build) = self.files.get(&script) else {
                continue;
            };
            if declares(&build.text, relative)
                || native.contains(&(script.clone(), relative.to_string()))
            {
                recipes.insert((src.clone(), script, dst.clone()));
            }
        }
        for (src, rel, name) in self.data.unresolved.clone() {
            if rel != "mod" || !src.starts_with(&format!("{dir}/")) {
                continue;
            }
            let folder = src.rsplit_once('/').ok_or("folder")?.0;
            let script = format!("{folder}/check.sh");
            let Some(build) = self.files.get(&script) else {
                continue;
            };
            let unit = folder.rsplit_once('/').ok_or("folder")?.1;
            let mut candidates = Vec::new();
            for leaf in [format!("{name}.rs"), format!("{name}/mod.rs")] {
                for relative in [format!("{unit}/{leaf}"), leaf] {
                    if declares(&build.text, &relative)
                        || native.contains(&(script.clone(), relative.clone()))
                    {
                        candidates.push(format!("{dir}/{relative}"));
                    }
                }
            }
            if let [dst] = candidates.as_slice() {
                self.data.unresolved.remove(&(src.clone(), rel, name));
                self.data.link(&src, "mod", dst);
                recipes.insert((src, script, dst.clone()));
            }
        }
        for (src, script, dst) in recipes {
            self.data.nodes.insert(dst.clone());
            self.data.link(&src, "staged_by", &script);
            self.data.link(&script, "declares_output", &dst);
        }
        let plan = format!("{repo}/ci/peers.json");
        let peers: serde_json::Value =
            serde_json::from_str(&self.files.get(&plan).ok_or("peers")?.text)?;
        for row in peers.as_array().ok_or("peers")? {
            let key = row[0].as_str().ok_or("peer")?;
            let pin = row[2].as_str().ok_or("rev")?;
            let id = format!("{key}@{pin}");
            self.data.link(&plan, "pins", &id);
            if let Some(head) = self.repos.get(key) {
                if head != pin {
                    self.data
                        .unresolved
                        .insert((plan.clone(), "revision".into(), id));
                } else {
                    self.data.link(&id, "binds", &format!("{key}/Cargo.toml"));
                }
            }
        }
        Ok(())
    }
}

#[test]
fn outputs_require_the_full_destination() {
    let s =
        "cp a/part.rs \\\n b/x.rs \"$out/k/\"\njq . c > \"$out/k/b.json\"\ncp q \"$out/p/mod.rs\"";
    for p in ["k/part.rs", "k/x.rs", "k/b.json", "p/mod.rs"] {
        assert!(declares(s, p));
    }
    for p in ["k/art.rs", "p/x.rs", "p/b.json", "k/mod.rs"] {
        assert!(!declares(s, p));
    }
}

#[test]
fn rust_materialization_requires_its_recipe_and_all_originals() {
    fn file(text: &str) -> crate::git::File {
        crate::git::File {
            bytes: text.len(),
            lines: text.lines().count(),
            id: crate::hash(text.as_bytes()),
            text: text.into(),
        }
    }
    let mut g = Graph::default();
    let prefix = "wtn-zyme/proof/induction";
    let plan = "wtn-zyme/examples/blood/live/pair/outputs.rs";
    g.files.insert(
        plan.into(),
        file(include_str!("../../examples/blood/live/pair/outputs.rs")),
    );
    g.files.insert("wtn-zyme/ci/peers.json".into(), file("[]"));
    for scope in ["choice", "approval"] {
        let script = format!("{prefix}/{scope}/check.sh");
        g.files.insert(
            script,
            file(&format!(
                "set -eu\nexec sh ci/blood/live.sh {scope} \"$@\"\n"
            )),
        );
        for output in outputs::outputs(scope).unwrap() {
            for key in output.sources {
                g.files.insert(format!("wtn-zyme/{key}"), file(""));
            }
        }
    }
    let runner = format!("{prefix}/approval/runner.rs");
    let target = format!("{prefix}/approval/selector.rs");
    let script = format!("{prefix}/approval/check.sh");
    g.data.link(&runner, "include", &target);
    g.data
        .unresolved
        .insert((runner.clone(), "mod".into(), "history".into()));
    g.staged_inputs("wtn-zyme").unwrap();
    assert!(g.data.faults.is_empty());
    assert!(g.data.unresolved.is_empty());
    assert!(
        g.data
            .edges
            .contains(&(runner.clone(), "staged_by".into(), script.clone()))
    );
    assert!(g.data.edges.contains(&(
        runner,
        "mod".into(),
        format!("{prefix}/approval/history.rs")
    )));
    assert!(g.data.edges.contains(&(
        target.clone(),
        "derived_from".into(),
        format!("{prefix}/choice/runner.rs")
    )));
    assert!(
        g.data
            .edges
            .contains(&(script.clone(), "declares_output".into(), target.clone()))
    );
    g.files.remove("wtn-zyme/src/checks/confirmation.json");
    g.files.insert(target.clone(), file(""));
    g.native_outputs("wtn-zyme").unwrap();
    assert!(
        g.data
            .faults
            .contains(&(script.clone(), "duplicate_output".into(), target))
    );
    assert!(g.data.faults.iter().any(|edge| edge.1 == "missing_input"));
    g.files.insert(plan.into(), file("other"));
    assert!(g.native_outputs("wtn-zyme").unwrap().is_empty());
    assert!(
        g.data
            .faults
            .contains(&(script, "staging_plan".into(), plan.into()))
    );
}
