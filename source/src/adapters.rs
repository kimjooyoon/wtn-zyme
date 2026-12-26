use crate::{Graph, Result};
use std::collections::BTreeSet;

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
    pub fn staged_inputs(&mut self, repo: &str) -> Result<()> {
        let dir = format!("{repo}/proof/induction");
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
            if declares(&build.text, relative) {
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
                    if declares(&build.text, &relative) {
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
