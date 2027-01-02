use super::*;
use snapshot::{Scopes, Sources};

const GENERATED: &str = "bytes/LivePrice.lean";
const TABLE: &str = "src/blood/table.rs";
const COVERAGE: &str = "ci/blood/coverage";

#[derive(PartialEq, Eq)]
struct Inputs {
    graph: Catalog,
    sources: Sources,
}

impl Inputs {
    fn pinned() -> Self {
        Self {
            graph: Catalog::pinned(),
            sources: wtn_zyme::blood_sources()
                .map(|(key, sha)| (key.to_owned(), sha.to_owned()))
                .collect(),
        }
    }

    fn local(&self) -> Result<Self> {
        let mut graph = Catalog::load(None)?;
        let mut sources = Sources::new();
        for key in graph.imports.keys() {
            let sha = if key == GENERATED {
                self.sources.get(key).ok_or("missing_generated")?.clone()
            } else {
                digest(Path::new(key))?
            };
            sources.insert(key.clone(), sha);
        }
        for id in ["deals", "wtn"] {
            let members = self.graph.groups.get(id).ok_or("peer_scope")?;
            if graph.groups.insert(id.into(), members.clone()).is_some() {
                return Err("reserved_scope".into());
            }
            for key in members {
                if !key.starts_with(&format!("{id}/")) {
                    return Err("peer_path".into());
                }
                graph
                    .imports
                    .insert(key.clone(), self.graph.imports[key].clone());
                sources.insert(key.clone(), self.sources[key].clone());
            }
        }
        Ok(Self { graph, sources })
    }

    fn changes(&self, next: &Self) -> Result<Plan> {
        let changed: BTreeSet<_> = self
            .sources
            .keys()
            .chain(next.sources.keys())
            .filter(|k| {
                self.sources.get(*k) != next.sources.get(*k)
                    || self.graph.imports.get(*k) != next.graph.imports.get(*k)
            })
            .cloned()
            .collect();
        let removed = self
            .graph
            .groups
            .keys()
            .filter(|k| !next.graph.groups.contains_key(*k))
            .cloned()
            .collect();
        let mut groups = vec![];
        let mut modules = BTreeSet::new();
        for (id, keys) in &next.graph.groups {
            let closure = next.graph.order(keys)?;
            if self.graph.groups.get(id) != Some(keys)
                || closure.iter().any(|k| changed.contains(k))
            {
                groups.push(id.clone());
                modules.extend(closure);
            }
        }
        Ok(Plan {
            changed,
            groups,
            removed,
            modules,
        })
    }
}

#[derive(PartialEq, Eq)]
struct Plan {
    changed: BTreeSet<String>,
    groups: Vec<String>,
    removed: Vec<String>,
    modules: BTreeSet<String>,
}

impl Plan {
    fn summary(&self, checked: bool) -> Value {
        let status = if !checked {
            "plan"
        } else if self.groups.is_empty() && self.removed.is_empty() {
            "unchanged"
        } else {
            "review"
        };
        json!({"v":1,"status":status,"domain":["proof/**/*.lean","verification/**/*.lean"],
            "changes":self.changed.len(),"groups":self.groups.len(),"modules":self.modules.len(),
            "removed":self.removed.len(),"first":self.groups.iter().take(4).collect::<Vec<_>>(),
            "checked":if checked {self.groups.len()} else {0},"full":false,
            "current":null,"authority":[]})
    }

    fn record(&self, out: &Path) -> Result<()> {
        writeln!(
            fs::File::create_new(out.join("plan.json"))?,
            "{}",
            json!({"v":1,"status":"plan","sources":self.changed,"affected":self.groups,
                "removed":self.removed,"compile":self.modules,"full":false,"authority":[]})
        )?;
        Ok(())
    }
}

fn pins() -> Scopes {
    wtn_zyme::blood_scopes()
        .map(|(k, n, sha)| (k.into(), (n, sha.into())))
        .collect()
}

fn review(old: &Inputs, mut now: Inputs, mut plan: Plan, out: &Path) -> Result<Value> {
    fs::create_dir(out)?;
    let mut scopes = pins();
    let mut coverage = evidence::baseline()?;
    if snapshot::table(&old.graph, &old.sources, &scopes)? != fs::read_to_string(TABLE)?
        || !coverage.keys().eq(scopes.keys())
        || fs::read(COVERAGE)? != include_bytes!("../../ci/blood/coverage")
    {
        return Err("baseline".into());
    }
    if plan.groups.is_empty() && plan.removed.is_empty() {
        plan.record(out)?;
        return Ok(plan.summary(true));
    }
    let base = env::current_dir()?.join(env::var("ZYME_BLOOD_STAGE")?);
    if plan.modules.contains(GENERATED) {
        fs::create_dir(base.join("bytes"))?;
        price::generate(&base)?;
        now.sources
            .insert(GENERATED.into(), digest(&base.join(GENERATED))?);
        plan = old.changes(&now)?;
    }
    plan.record(out)?;
    for id in &plan.removed {
        scopes.remove(id);
        coverage.remove(id);
    }
    if !plan.groups.is_empty() {
        run(
            Command::new("sh")
                .arg("ci/blood/tools.sh")
                .arg(&base)
                .arg("edits")
                .stdout(Stdio::from(io::stderr())),
            "tools",
        )?;
        let mut build = Build::new(&base, &now.graph)?;
        let dir = out.join("groups");
        fs::create_dir(&dir)?;
        for id in &plan.groups {
            let row = build.check(id, &dir).map_err(|e| format!("{id} {e}"))?;
            let pin = row[4].as_str().ok_or("pin")?;
            let index = evidence::index(&dir.join(id), pin)?;
            for item in index["sources"].as_array().ok_or("sources")? {
                let key = item[0].as_str().ok_or("source")?;
                if item[1] != now.sources[key] {
                    return Err("source_changed".into());
                }
            }
            scopes.insert(id.clone(), (roots(&index)?.len(), pin.to_owned()));
            coverage.insert(id.clone(), evidence::fingerprint(&index)?);
        }
        if build.done != plan.modules {
            return Err("incomplete".into());
        }
    }
    let mut final_inputs = old.local()?;
    if plan.modules.contains(GENERATED) {
        final_inputs
            .sources
            .insert(GENERATED.into(), digest(&base.join(GENERATED))?);
    }
    if now != final_inputs
        || fs::read(TABLE)? != include_bytes!("../../src/blood/table.rs")
        || fs::read(COVERAGE)? != include_bytes!("../../ci/blood/coverage")
    {
        return Err("source_changed".into());
    }
    let table = snapshot::table(&now.graph, &now.sources, &scopes)?;
    let mut file = fs::File::create_new(out.join("coverage"))?;
    for (id, value) in coverage {
        writeln!(file, "{id} {value}")?;
    }
    fs::File::create_new(out.join("table.rs"))?.write_all(table.as_bytes())?;
    Ok(plan.summary(true))
}

pub(super) fn unchanged(scopes: &[&str]) -> Result<()> {
    let pinned = Inputs::pinned();
    let local = pinned.local()?;
    for scope in scopes {
        let modules = pinned.graph.groups.get(*scope).ok_or("scope")?;
        if local.graph.groups.get(*scope) != Some(modules)
            || pinned.graph.order(modules)?.iter().any(|k| {
                pinned.graph.imports.get(k) != local.graph.imports.get(k)
                    || pinned.sources.get(k) != local.sources.get(k)
            })
        {
            return Err(format!("capture_scope:{scope}").into());
        }
    }
    Ok(())
}

pub(super) fn run_edits(out: Option<&Path>) -> Result<Value> {
    let old = Inputs::pinned();
    let now = old.local()?;
    let plan = old.changes(&now)?;
    match out {
        Some(path) => review(&old, now, plan, path),
        None => Ok(plan.summary(false)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_change_is_never_a_portfolio_or_permission() {
        let old = Inputs::pinned();
        let now = old.local().unwrap();
        assert!(old == now);
        let plan = old.changes(&now).unwrap();
        assert_eq!(plan.summary(false)["status"], "plan");
        let answer = plan.summary(true);
        assert_eq!(answer["status"], "unchanged");
        assert_eq!(answer["checked"], 0);
        assert_eq!(answer["full"], false);
        assert_eq!(answer["authority"], json!([]));
        assert!(answer["current"].is_null());
        assert_eq!(
            snapshot::table(&old.graph, &old.sources, &pins()).unwrap(),
            fs::read_to_string(TABLE).unwrap()
        );
    }

    #[test]
    fn local_pool_matches_agent_edges_and_coalesces_overlap() {
        let old = Inputs::pinned();
        for keys in [
            vec![
                "proof/ledger/Instances.lean",
                "proof/ledger/CommitView.lean",
            ],
            vec![
                "proof/ledger/Book.lean",
                "proof/ledger/Frame.lean",
                "proof/ledger/ReuseRead.lean",
            ],
            vec!["proof/induction/price/PriceEvidence.lean"],
            vec![GENERATED],
        ] {
            let mut now = Inputs::pinned();
            for k in &keys {
                now.sources.get_mut(*k).unwrap().clear();
            }
            let plan = old.changes(&now).unwrap();
            let mut found = vec![];
            loop {
                let reply = wtn_zyme::Agent::preview_task(
                    &json!("blood_lean"),
                    &json!([["impact", keys, found.len()]]),
                )
                .unwrap();
                let page = &reply[0]["preview"];
                found.extend(
                    page["rows"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|r| r[0].as_str().unwrap().to_owned()),
                );
                if page["next"].is_null() {
                    break;
                }
            }
            assert_eq!(plan.groups, found);
            if keys[0].ends_with("Instances.lean") {
                assert_eq!(plan.groups, ["ledger"]);
            }
            if keys[0].ends_with("PriceEvidence.lean") {
                assert!(plan.modules.contains(GENERATED));
            }
            assert_eq!(plan.changed.len(), keys.len());
            assert_eq!(plan.summary(false)["checked"], 0);
            assert_eq!(plan.summary(true)["status"], "review");
            assert!(!plan.modules.contains("wtn/Chain.lean"));
        }
    }

    #[test]
    fn new_and_removed_scopes_and_import_edits_are_explicit() {
        let old = Inputs::pinned();
        let mut now = Inputs::pinned();
        let path = "proof/future/Next.lean";
        let dep = "proof/ledger/Book.lean";
        now.sources.insert(path.into(), "a".repeat(64));
        now.graph.groups.insert("future".into(), vec![path.into()]);
        now.graph.imports.insert(path.into(), vec![dep.into()]);
        let add = old.changes(&now).unwrap();
        assert_eq!(add.groups, ["future"]);
        assert!(add.modules.contains(dep));
        let drop = now.changes(&old).unwrap();
        assert_eq!(drop.removed, ["future"]);
        assert!(drop.groups.is_empty());
        assert_eq!(drop.summary(true)["status"], "review");
        let mut rewired = Inputs::pinned();
        rewired
            .graph
            .imports
            .get_mut("proof/ledger/CommitView.lean")
            .unwrap()
            .clear();
        assert_eq!(old.changes(&rewired).unwrap().groups, ["ledger"]);
        now.graph.imports.get_mut(dep).unwrap().push(path.into());
        assert!(old.changes(&now).is_err());
    }
}
