use super::*;
use std::collections::{BTreeMap, BTreeSet};

pub type Map = BTreeMap<String, Vec<String>>;
#[derive(Clone, PartialEq, Eq)]
pub struct Catalog {
    pub imports: Map,
    pub groups: Map,
}

pub fn name(path: &str) -> &str {
    path.rsplit('/')
        .next()
        .unwrap()
        .strip_suffix(".lean")
        .unwrap()
}

fn scan(dir: &Path, base: &Path, paths: &mut BTreeSet<String>) -> Result<()> {
    for e in fs::read_dir(dir)? {
        let e = e?;
        let p = e.path();
        let kind = e.file_type()?;
        if kind.is_dir() {
            scan(&p, base, paths)?;
        } else if p.extension().is_some_and(|s| s == "lean") {
            let key = p.strip_prefix(base)?.to_str().ok_or("encoding")?;
            if !kind.is_file()
                || !key
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_/.".contains(&c))
                || !paths.insert(key.into())
            {
                return Err("module_path".into());
            }
        }
    }
    Ok(())
}

fn group(key: &str) -> &str {
    let path = key.rsplit_once('/').unwrap().0;
    if path == "proof/ledger" && name(key).starts_with("Reuse") {
        "ledger_reuse"
    } else {
        path.rsplit('/').next().unwrap()
    }
}

fn resolve(paths: &BTreeSet<String>, key: &str, m: &str) -> Result<String> {
    let local = key.rsplit_once('/').unwrap().0;
    let explicit = match (group(key), m) {
        ("induction", "Projection") => "proof/ledger",
        ("approval", "Policy") => "proof/induction/choice",
        ("lanes" | "reuse", "Layout") | ("refine", "Budget") => "proof",
        ("rewardrestart" | "rewardsession" | "targethistory", "Circuit") => {
            "proof/induction/rewardread"
        }
        _ => local,
    };
    let first = format!("{explicit}/{m}.lean");
    if paths.contains(&first) {
        return Ok(first);
    }
    let mut it = paths
        .iter()
        .filter(|k| name(k) == m && !matches!(group(k), "deals" | "wtn"));
    if explicit == local
        && !matches!(local, "deals" | "wtn")
        && let (Some(dep), None) = (it.next(), it.next())
    {
        return Ok(dep.clone());
    }
    Err(format!("import {key} {m}").into())
}

pub fn source(base: &Path, key: &str) -> PathBuf {
    if key.starts_with("proof/") || key.starts_with("verification/") {
        PathBuf::from(key)
    } else {
        base.join(key)
    }
}

impl Catalog {
    pub fn pinned() -> Self {
        let mut imports = Map::new();
        let mut groups = Map::new();
        for (key, scope, deps) in wtn_zyme::blood_modules() {
            imports.insert(key.into(), deps.map(String::from).collect());
            groups.entry(scope.into()).or_default().push(key.into());
        }
        Self { imports, groups }
    }

    pub fn load(base: Option<&Path>) -> Result<Self> {
        let mut paths = BTreeSet::new();
        for dir in ["proof", "verification"] {
            scan(Path::new(dir), Path::new(""), &mut paths)?;
        }
        let virtual_key = "bytes/LivePrice.lean";
        paths.insert(virtual_key.into());
        if let Some(dir) = base {
            for scope in ["wtn", "deals"] {
                if dir.join(scope).is_dir() {
                    scan(&dir.join(scope), dir, &mut paths)?;
                }
            }
        }
        let mut imports = Map::new();
        let mut groups = Map::new();
        for key in &paths {
            let text = if key == virtual_key {
                "import PriceEvidence".into()
            } else {
                fs::read_to_string(source(base.unwrap_or(Path::new("")), key))?
            };
            let mut deps = vec![];
            for line in text.lines().map(str::trim) {
                let Some(m) = line.strip_prefix("import ") else {
                    continue;
                };
                if matches!(m.split('.').next(), Some("Lean" | "Std" | "Init")) {
                    continue;
                }
                deps.push(resolve(&paths, key, m)?);
            }
            imports.insert(key.clone(), deps);
            groups
                .entry(group(key).to_owned())
                .or_default()
                .push(key.clone());
        }
        Ok(Self { imports, groups })
    }

    pub fn order(&self, roots: &[String]) -> Result<Vec<String>> {
        let mut out = Vec::new();
        let mut stack: Vec<_> = roots.iter().map(|s| (s, false)).collect();
        let mut entered = BTreeSet::new();
        while let Some((key, exit)) = stack.pop() {
            if out.contains(key) {
                continue;
            }
            if exit {
                out.push(key.clone());
                continue;
            }
            if !entered.insert(key) {
                return Err("cycle".into());
            }
            stack.push((key, true));
            stack.extend(
                self.imports
                    .get(key)
                    .ok_or("module")?
                    .iter()
                    .map(|s| (s, false)),
            );
        }
        Ok(out)
    }

    pub fn graph(&self) -> Value {
        let sizes: BTreeMap<_, _> = self.groups.iter().map(|(k, v)| (k, v.len())).collect();
        json!({"v":1,"engine":"blood-lean","kernel":KERNEL,"frontend":"lean:4.34.1",
            "files":self.imports.len()-1,"generated":["bytes/LivePrice.lean"],"groups":sizes,
            "peers":["wtn","deals"],"find":["find","path_or_module","offset"],
            "query":["query"],"status":"index_only","current":null,
            "edits":["sh","ci/blood/check.sh","edits","[NEW_DIR]"],
            "verify":["sh","ci/blood/check.sh","group|all"],"authority":[]})
    }

    pub fn find(&self, term: &str, offset: usize) -> Result<Value> {
        if term.is_empty() || term.len() > 128 {
            return Err("query".into());
        }
        let matched: Vec<_> = self
            .imports
            .keys()
            .filter(|k| k.to_ascii_lowercase().contains(&term.to_ascii_lowercase()))
            .collect();
        let mut rows = vec![];
        let mut end = offset;
        for &key in matched.get(offset..).ok_or("offset")?.iter().take(4) {
            rows.push(json!([
                key,
                group(key),
                self.imports[key],
                self.imports
                    .iter()
                    .filter(|(_, deps)| deps.contains(key))
                    .map(|(k, _)| k)
                    .collect::<Vec<_>>()
            ]));
            end += 1;
        }
        Ok(
            json!({"v":1,"columns":["source","scope","imports","used_by"],"rows":rows,
            "total":matched.len(),"next":(end<matched.len()).then_some(end)}),
        )
    }
}
