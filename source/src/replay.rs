use crate::{Graph, LIMIT, Result, Value, git, hash, json};
use std::{fs::File, io::Read, path::Path};

const BYTES: usize = 8 << 20;

pub fn load(path: &Path, pin: &str) -> Result<Graph> {
    decode(&read(path)?, pin)
}

fn read(path: &Path) -> Result<Vec<u8>> {
    let file = File::open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > BYTES as u64 {
        return Err("size".into());
    }
    let mut bytes = Vec::new();
    file.take(BYTES as u64 + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub(crate) fn document(path: &Path, pin: &str) -> Result<Value> {
    restore(&read(path)?, pin).map(|(_, document)| document)
}

pub(crate) fn decode(bytes: &[u8], pin: &str) -> Result<Graph> {
    restore(bytes, pin).map(|(graph, _)| graph)
}

fn restore(bytes: &[u8], pin: &str) -> Result<(Graph, Value)> {
    if bytes.len() > BYTES || hash(bytes) != pin {
        return Err("digest".into());
    }
    let v: Value = serde_json::from_slice(bytes)?;
    if v["v"] != 1 || v["ok"] != true || v["hold"] != json!([]) || v["limit"] != LIMIT {
        return Err("status".into());
    }
    let mut g = Graph::default();
    for (name, row) in v["repo"].as_object().ok_or("repo")? {
        let rev = row[0].as_str().ok_or("rev")?;
        if name.is_empty()
            || !matches!(rev.len(), 40 | 64)
            || !rev.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err("repo".into());
        }
        g.repos.insert(name.clone(), rev.into());
    }
    for (path, row) in v["files"].as_object().ok_or("files")? {
        let (repo, _) = path.split_once('/').ok_or("file")?;
        let (lines, bytes, id): (usize, usize, String) = serde_json::from_value(row.clone())?;
        if !g.repos.contains_key(repo)
            || lines > bytes
            || bytes > BYTES
            || !matches!(id.len(), 40 | 64)
            || !id.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err("file".into());
        }
        g.files.insert(
            path.clone(),
            git::File {
                id,
                lines,
                bytes,
                text: String::new(),
            },
        );
    }
    g.epoch = v["epoch"].as_str().ok_or("epoch")?.into();
    g.data.files = g.files.keys().cloned().collect();
    g.data.nodes = serde_json::from_value(v["nodes"].clone())?;
    g.data.edges = serde_json::from_value(v["edges"].clone())?;
    g.data.defs = serde_json::from_value(v["defines"].clone())?;
    g.data.dupes = serde_json::from_value(v["copies"].clone())?;
    g.data.unresolved = serde_json::from_value(v["unresolved"].clone())?;
    if let Some(proof) = v.get("push") {
        crate::change::binding(&v)?;
        g.push = Some(proof.clone());
    }
    g.baseline = serde_json::from_value(v["before"].clone())?;
    g.inventory = crate::inventory::Inventory::collect(&g);
    g.changed = g.baseline.keys().cloned().collect();
    if g.report() != v {
        return Err("format".into());
    }
    g.epoch = pin.into();
    Ok((g, v))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn evidence_has_no_sources_and_cannot_reuse_foreign_receipts() {
        let mut g = crate::tests::workspace();
        g.connect().unwrap();
        g.baseline.insert("lines/src/state.rs".into(), 2);
        g.changed = g.baseline.keys().cloned().collect();
        let mut v = g.report();
        let b = serde_json::to_vec(&v).unwrap();
        let pin = hash(&b);
        let restored = decode(&b, &pin).unwrap();
        assert!(decode(&b, &"0".repeat(64)).is_err());
        for req in [
            json!(["file", "lines/src/state.rs"]),
            json!(["where", "read"]),
            json!(["changed"]),
            json!(["impact", "lines/src/state.rs"]),
            json!(["route", ["wtn#app", "lines/src/state.rs"]]),
        ] {
            let a = g.ask(&req).unwrap();
            let b = restored.ask(&req).unwrap();
            assert_eq!(a[3], b[3]);
            assert_ne!(a[0], b[0]);
        }
        assert!(
            restored
                .ask(&json!(["slice", ["lines/src/state.rs", 1, 1]]))
                .is_none()
        );
        for (key, val) in [
            ("review", json!([])),
            ("hold", json!([["a", "b", "c"]])),
            ("limit", json!(401)),
            ("ok", json!(false)),
        ] {
            let old = v[key].take();
            v[key] = val;
            let b = serde_json::to_vec(&v).unwrap();
            assert!(decode(&b, &hash(&b)).is_err());
            v[key] = old;
        }
    }
}
