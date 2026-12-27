use super::{Key, catalog, intent::intents, observe, workflow::workflow};
use crate::{BTreeMap, BTreeSet, Graph, Value, hash, json};
mod checks;
mod claims;
#[cfg(test)]
mod handoff_tests;
#[cfg(test)]
mod isolation;
#[cfg(test)]
mod renewal_tests;
use claims::groups;
mod pack;
mod refill;
mod request;
mod speed;

#[cfg(test)]
fn pinned_graph() -> Graph {
    let mut g = Graph {
        epoch: "b".repeat(64),
        ..Graph::default()
    };
    let pins: Value = serde_json::from_str(include_str!("../../../ci/source.json")).unwrap();
    g.repos.insert("wtn-zyme".into(), "a".repeat(40));
    for pin in pins.as_array().unwrap() {
        g.repos.insert(
            pin[0].as_str().unwrap().into(),
            pin[2].as_str().unwrap().into(),
        );
    }
    g
}

fn split(g: &Graph, ranks: &[usize], workers: usize) -> Option<Vec<Vec<usize>>> {
    if !(1..=32).contains(&workers) {
        return None;
    }
    if ranks.is_empty() {
        return Some(vec![Vec::new(); workers]);
    }
    pack::pack(groups(g, ranks), workers, &BTreeMap::new())
}

fn ticket(g: &Graph, slots: &[Vec<usize>]) -> Option<String> {
    let mut stamp = hash(&serde_json::to_vec(&("work/3", &g.epoch, slots)).ok()?);
    stamp.truncate(32);
    Some(stamp)
}

impl Graph {
    pub(crate) fn tests_for<'a>(&'a self, id: &str) -> impl Iterator<Item = &'a str> {
        let start = (id.to_string(), String::new(), String::new());
        let key = id.to_string();
        self.data
            .edges
            .range(start..)
            .take_while(move |(a, _, _)| *a == key)
            .filter(|(_, r, file)| {
                matches!(r.as_str(), "test" | "checked_by")
                    && file.starts_with("wtn-zyme/tests/")
                    && self.data.files.contains(file)
            })
            .map(|(_, _, file)| file.as_str())
    }

    fn inputs_for(&self, family: Key) -> Option<BTreeSet<&'static str>> {
        let needs = catalog().specs[family]["needs"].as_array()?;
        let mut inputs: BTreeSet<_> = intents()[family].reference.into_iter().collect();
        for n in needs {
            inputs.insert(n.as_str()?);
        }
        Some(inputs)
    }

    fn packet(&self, id: &str) -> Option<Vec<Value>> {
        let c = catalog();
        let item = c.items.get(id)?;
        let f = item.family;
        let mut out = vec![
            json!([id, self.inventory.state(id), workflow(f).id]),
            json!([
                "after",
                item.after,
                "check",
                item.check,
                "lower_any",
                workflow(f).gains()
            ]),
        ];
        if let Some(v) = self.bound_task(id) {
            out.push(json!(["preview", v[2]]));
            out.extend(super::fixtures::facts(self, id));
        }
        for n in self.inputs_for(f)? {
            let repo = n.split_once('#')?.0;
            let role = if intents()[f].reference.contains(&n) {
                "reference"
            } else {
                "needs"
            };
            out.push(json!([
                role,
                n,
                self.inventory.available(n),
                self.repos.get(repo)
            ]));
        }
        for file in self.tests_for(id) {
            let source = self.files.get(file)?;
            out.push(json!(["test", file, source.id, source.lines]));
        }
        out.push(json!(["probe", item.probe]));
        out.push(json!(["reject", item.reject]));
        Some(out)
    }

    pub fn work_rows(&self, key: &Value) -> Option<Vec<Value>> {
        if let Some((op, tail)) = key.as_array().and_then(|v| v.split_first())
            && let Some(op) = op.as_str()
        {
            return request::query(self, op, tail);
        }
        if key == "costs" {
            return request::costs(self);
        }
        if key == "trials" {
            return Some(self.trial_index());
        }
        if key == "ledger" || key == "gather" {
            if let Some(v) = &self.ledger {
                let rows = v.as_array()?;
                let gather = key == "gather";
                if !gather || rows.iter().any(|r| r[0] == "gather") {
                    return Some(
                        rows.iter()
                            .filter(|r| {
                                (r[0] == "gather") == gather
                                    || (gather && matches!(r[0].as_str(), Some("source" | "pins")))
                            })
                            .cloned()
                            .collect(),
                    );
                }
            }
            return Some(vec![json!([
                "hold",
                "unmeasured",
                key,
                self.repos.get("wtn-zyme")
            ])]);
        }
        if key == "advance" {
            let path = "wtn-zyme/source/src/advance.rs";
            if let Some(r) = &self.comparison {
                return Some(vec![
                    json!([
                        "hold",
                        r["hold"],
                        "eligible",
                        r["eligible"],
                        "dispatch",
                        false
                    ]),
                    json!([
                        "remaining",
                        r["remaining"],
                        "minimum",
                        r["minimum"],
                        "selected",
                        r["selected"],
                        "resolved",
                        r["resolved"]
                    ]),
                    json!(["next", r["next"]]),
                    json!(["evidence", r["evidence"]]),
                    json!(["synthetic", r["controls"]]),
                    json!(["from", r["from"], r["receipts"][0]]),
                    json!(["to", r["to"], r["receipts"][1]]),
                    json!(["changed", r["changed"], "unresolved", r["unresolved"]]),
                ]);
            }
            let rev = self.repos.get("wtn-zyme")?;
            if !self.files.contains_key(path) {
                return Some(vec![json!(["hold", "missing_run_selector", rev])]);
            }
            return Some(vec![
                json!(["source", path, self.files.get(path)?.id, rev]),
                json!([
                    "read_remote",
                    ["main", "native/check"],
                    "dispatch",
                    false,
                    "authority",
                    []
                ]),
                json!(["status", ["wtn-zyme-source", 12, 0], "metadata_only"]),
                json!(["verify", ["wtn-zyme-source", 12], "both_success_required"]),
                json!(["serve", ["wtn-zyme-source", 12, 17], "read_only"]),
            ]);
        }
        let c = catalog();
        let b = self.pending_batch();
        let mut out = vec![];
        if key == "checks" {
            let mut checks: BTreeMap<_, Vec<_>> = BTreeMap::new();
            for &i in &b.ranks {
                for file in self.tests_for(&c.order[i]) {
                    let ids = checks.entry(file).or_default();
                    if ids.last() != Some(&(i + 1)) {
                        ids.push(i + 1);
                    }
                }
            }
            for (file, ranks) in checks {
                let source = self.files.get(file)?;
                out.push(json!([file, source.id, ranks]));
            }
            return Some(out);
        }
        if key == "versions" {
            let mut deps = BTreeMap::new();
            for (file, r, from) in &self.data.unresolved {
                if r != "revision" {
                    continue;
                }
                let (name, sha) = from.split_once('@')?;
                let role = if file == "wtn-zyme/ci/peers.json" {
                    "reference"
                } else {
                    "lock"
                };
                deps.entry((role, file))
                    .or_insert_with(Vec::new)
                    .push(json!([name, sha, self.repos.get(name)]));
            }
            for ((role, file), entries) in deps {
                out.push(json!([role, file, entries]));
            }
            return Some(out);
        }
        let drift = self
            .data
            .unresolved
            .iter()
            .filter(|(_, r, _)| r == "revision")
            .count();
        if key == "pins" {
            let mut links = BTreeMap::<_, BTreeSet<_>>::new();
            for &i in &b.ranks {
                for n in self.inputs_for(c.items[&c.order[i]].family)? {
                    links.entry(n.split_once('#')?.0).or_default().insert(n);
                }
            }
            out.push(json!([
                "snapshot_mismatch",
                observe::pins(self).ok()?,
                "different_revisions",
                drift,
                ["work", "versions"]
            ]));
            for (repo, rev) in &self.repos {
                out.push(json!([
                    repo,
                    rev,
                    links.remove(repo.as_str()).unwrap_or_default()
                ]));
            }
            for (repo, missing) in links {
                out.push(json!([repo, null, missing]));
            }
            return Some(out);
        }
        if let Some(id) = key.as_str().filter(|k| !k.is_empty()) {
            return self.packet(id);
        }
        let (workers, lane) = match key.as_array().map(Vec::as_slice) {
            Some([n, i, t]) => (n.as_u64()?, Some((i.as_u64()?, t.as_str()?))),
            None if key == "" => (3, None),
            None => (key.as_u64()?, None),
            _ => return None,
        };
        let slots = split(self, &b.ranks, workers as usize)?;
        let ticket = ticket(self, &slots)?;
        let skew = observe::pins(self).ok()?;
        if let Some((i, stamp)) = lane {
            if stamp != ticket || skew != 0 {
                return Some(vec![json!([
                    "hold",
                    if skew == 0 { "stale" } else { "pins" },
                    ["work", workers]
                ])]);
            }
            for &rank in slots.get(i as usize)? {
                let id = &c.order[rank];
                let op = self.bound_task(id).map(|row| &row[2]);
                out.push(json!([
                    rank + 1,
                    id,
                    self.inventory.state(id),
                    c.items[id].after,
                    op
                ]));
            }
            return Some(out);
        }
        out.push(
            json!({"remaining":b.summary["remaining"],"minimum":b.summary["minimum"],
            "scheduled":b.ranks.len(),"verified":self.inventory.verified.len(),
            "scope":["work",["scope","[workers,lane,ticket]"]],"snapshot_mismatch":skew,"different_revisions":drift,"merge":false,"authority":[]}),
        );
        for (i, lane) in slots.iter().enumerate() {
            if lane.is_empty() {
                out.push(json!([i, "idle", "no_unowned_family"]));
                continue;
            }
            if skew != 0 {
                out.push(json!([i, "hold", ["work", "pins"]]));
                continue;
            }
            let families: BTreeSet<_> = lane.iter().map(|&j| c.items[&c.order[j]].family).collect();
            out.push(json!([
                i,
                lane.len(),
                families,
                ["work", [workers, i, ticket]]
            ]));
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_target_has_one_lane_and_no_family_is_split() {
        let g = Graph::default();
        let ranks = g.pending_batch().ranks;
        for n in 1..=32 {
            let slots = split(&g, &ranks, n).unwrap();
            let mut families = BTreeMap::new();
            for (i, lane) in slots.iter().enumerate() {
                for &rank in lane {
                    let c = catalog();
                    let family = c.items[&c.order[rank]].family;
                    assert_eq!(*families.entry(family).or_insert(i), i);
                }
            }
            let mut seen = slots.concat();
            seen.sort_unstable();
            assert_eq!(seen, ranks);
        }
        assert!(split(&g, &ranks, 0).is_none());
        assert!(split(&g, &ranks, 33).is_none());
    }

    #[test]
    fn a_shared_module_and_test_form_a_single_owner_even_transitively() {
        let mut g = Graph::default();
        let order = &catalog().order;
        let file = "wtn-zyme/tests/joint.rs";
        g.data.files.insert(file.into());
        for i in [0, 10] {
            g.data.link(&order[i], "checked_by", file);
        }
        for (i, s) in [(10, "x.rs"), (20, "x/file.rs")] {
            g.data.link(
                &order[i],
                "fixture",
                &format!("wtn-zyme/source/src/plan/fixtures/{s}"),
            );
        }
        assert_eq!(
            split(&g, &[0, 10, 20, 30], 3).unwrap(),
            [vec![0, 10, 20], vec![30], vec![]]
        );
    }

    #[test]
    fn resume_binds_graph_and_pins_without_promotion() {
        let mut g = Graph::default();
        let peers: Value = serde_json::from_str(include_str!("../../../ci/source.json")).unwrap();
        g.repos.insert("wtn-zyme".into(), "a".repeat(40));
        for p in peers.as_array().unwrap() {
            g.repos
                .insert(p[0].as_str().unwrap().into(), p[2].as_str().unwrap().into());
        }
        let rows = g.work_rows(&json!(3)).unwrap();
        let key = &rows[1][3][1];
        assert_eq!(rows[0]["merge"], false);
        assert_eq!(g.work_rows(key).unwrap().len() as u64, rows[1][1]);
        g.epoch = "new".into();
        assert_eq!(g.work_rows(key).unwrap()[0][1], "stale");
        g.repos.remove("lines");
        assert_eq!(g.work_rows(key).unwrap()[0][1], "pins");
    }
}
