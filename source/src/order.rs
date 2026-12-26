use crate::{Data, Graph, Result, Value, git, json, syntax};
use std::{collections::BTreeSet, path::Path};

const BIN: &str = "ecosystem/equivalence/order/src/bin/";
const PATCH: [&str; 6] = [
    "received_check.rs",
    "received/anchor.rs",
    "received/approved_check.rs",
    "received/follow_check.rs",
    "received/route_check.rs",
    "received/current_check.rs",
];

fn collect(data: &Data, root: &str, names: &[&str], patch: bool) -> Result<BTreeSet<String>> {
    let mut todo = names
        .iter()
        .map(|p| format!("{root}{p}"))
        .collect::<Vec<_>>();
    let mut seen = BTreeSet::new();
    while let Some(src) = todo.pop() {
        let rel = src.strip_prefix(root).ok_or("outside")?;
        if !rel.ends_with(".rs")
            || !data.files.contains(&src)
            || data.unresolved.iter().any(|e| e.0 == src)
        {
            return Err(format!("order:{rel}").into());
        }
        if !seen.insert(rel.to_string()) {
            continue;
        }
        for (_, kind, dst) in data
            .edges
            .range((src.clone(), String::new(), String::new())..)
            .take_while(|e| e.0 == src)
        {
            if kind == "include" || (!patch && matches!(kind.as_str(), "path" | "mod")) {
                if patch
                    && !names
                        .iter()
                        .any(|n| dst.starts_with(&format!("{root}{}/", n.trim_end_matches(".rs"))))
                {
                    return Err(format!("scope:{dst}").into());
                }
                todo.push(dst.clone());
            }
        }
    }
    Ok(seen)
}

fn inputs(data: &Data, repo: &str) -> Result<Value> {
    let root = format!("{repo}/{BIN}");
    let review = collect(data, &root, &["received.rs", "received_check.rs"], false)?;
    let overlay = collect(data, &root, &PATCH, true)?;
    if !overlay.is_subset(&review) {
        return Err("disconnected".into());
    }
    Ok(json!({"review":review,"overlay":overlay}))
}

pub fn emit() -> Result<()> {
    let root = Path::new(".");
    let repo = git::name(root)?;
    let mut g = Graph::default();
    git::load(&mut g, root, true, "HEAD")?;
    g.data.files = g.files.keys().cloned().collect();
    let prefix = format!("{repo}/{BIN}");
    for (name, f) in &g.files {
        if name.starts_with(&prefix) && name.ends_with(".rs") {
            syntax::scan(&mut g.data, name, &f.text);
        }
    }
    let doc = inputs(&g.data, &repo)?;
    println!("{doc}");
    Ok(())
}

impl Graph {
    pub fn order_inputs(&mut self, repo: &str) -> Result<()> {
        let plan = format!("{repo}/ci/order.json");
        let loader = format!("{repo}/ci/order.sh");
        let main = format!("{repo}/{BIN}received_check.rs");
        if !self.files.contains_key(&main) {
            return Ok(());
        }
        let Some(f) = self.files.get(&plan) else {
            self.data.fault(&main, "needs", &plan);
            return Ok(());
        };
        let actual: Value = serde_json::from_str(&f.text)?;
        let expected = inputs(&self.data, repo)?;
        if actual != expected {
            self.data.fault(&plan, "regenerate", "6");
        }
        self.data.link(&loader, "reads", &plan);
        for (kind, script) in [("review", "received"), ("overlay", "pinned")] {
            let from = format!("{repo}/ecosystem/equivalence/{script}.sh");
            let needle = format!("sh ci/order.sh {kind} ");
            if self.files.get(&from).is_none_or(|f| {
                !f.text
                    .lines()
                    .any(|line| line.trim_start().starts_with(&needle))
            }) {
                self.data.fault(&from, "needs", &loader);
            }
            self.data.link(&from, "via", &loader);
            for entry in expected[kind].as_array().ok_or("stage")? {
                let dst = format!("{repo}/{BIN}{}", entry.as_str().ok_or("path")?);
                self.data.link(&from, kind, &dst);
                if !actual[kind]
                    .as_array()
                    .is_some_and(|rows| rows.contains(entry))
                {
                    self.data.fault(&from, "unstaged", &dst);
                }
            }
        }
        Ok(())
    }
}

#[test]
fn overlay_keeps_reference_modules_and_follows_nested_parts() {
    let mut data = Data::default();
    for file in ["a.rs", "a/b.rs", "a/b/c.rs", "p.rs"] {
        data.files.insert(format!("x/{file}"));
    }
    data.link("x/a.rs", "include", "x/a/b.rs");
    data.link("x/a/b.rs", "include", "x/a/b/c.rs");
    data.link("x/a.rs", "path", "x/p.rs");
    let patch = collect(&data, "x/", &["a.rs"], true).unwrap();
    assert_eq!(patch.len(), 3);
    assert!(!patch.contains("p.rs"));
    assert_eq!(collect(&data, "x/", &["a.rs"], false).unwrap().len(), 4);
    data.link("x/a.rs", "include", "x/p.rs");
    assert!(collect(&data, "x/", &["a.rs"], true).is_err());
    data.files.remove("x/a/b.rs");
    assert!(collect(&data, "x/", &["a.rs"], false).is_err());
}
