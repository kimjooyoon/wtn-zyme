use crate::{Graph, Result, Value, git, json, push, span};
use std::{env, path::Path};

pub(crate) const MODEL: (&str, &[u8]) = (
    "proof/ledger/push_range.smt2",
    include_bytes!("../../proof/ledger/push_range.smt2"),
);
pub(crate) const FILE: &str = "wtn-zyme/src/actions/span.rs";

pub(crate) fn validate(v: &Value, head: &str) -> Option<Value> {
    let [edges, seal] = v.as_array()?.as_slice() else {
        return None;
    };
    let bounds = json!([seal[2], head]);
    let reply = span::select(&bounds, edges)?;
    (reply == *seal).then_some(reply)
}

pub(crate) fn binding(g: &Value) -> Result<Option<Value>> {
    let current = g["files"].get(FILE).is_some();
    match (g.get("push"), current) {
        (None, false) => Ok(None),
        (None, true) => Ok(Some(Value::Null)),
        (Some(v), true) => Ok(Some(
            validate(v, g["repo"]["wtn-zyme"][0].as_str().ok_or("push_head")?)
                .ok_or("push_graph")?,
        )),
        _ => Err("push_version".into()),
    }
}

impl Graph {
    pub(crate) fn compare_push(&mut self, root: &Path, base: Option<&str>) -> Result<()> {
        let proof = base.and_then(|s| {
            let head = self.repos.get("wtn-zyme")?;
            if !self.files.contains_key(FILE) {
                return None;
            }
            push::capture(root, s, head)
        });
        let from = proof
            .as_ref()
            .and_then(|row| row[1][2].as_str())
            .unwrap_or("HEAD^");
        self.compare(root, from)?;
        self.push = proof;
        Ok(())
    }

    pub(crate) fn push_rows(&self, i: Option<&Value>) -> Option<Vec<Value>> {
        if let Some(p) = &self.push {
            if let Some(i) = i {
                let j = usize::try_from(i.as_u64()?).ok()?;
                let edge = p[0].get(j)?;
                return Some(vec![json!([p[1][5], j, edge])]);
            }
            return Some(vec![
                p[1].clone(),
                json!(["files", self.changed.len(), ["changed", ""]]),
                json!(["work", "original"]),
                json!(["links", "wtn-zyme#push_range"]),
            ]);
        }
        i.is_none().then(|| {
            vec![
                json!(["hold", "unverified", "push_range"]),
                json!(["files", self.changed.len(), ["changed", ""]]),
            ]
        })
    }
}

pub(crate) fn before(root: &Path) -> Result<Option<String>> {
    if git::name(root)? != "wtn-zyme" {
        return Ok(None);
    }
    Ok(env::var("ZYME_BEFORE").ok())
}

#[cfg(test)]
mod tests;
