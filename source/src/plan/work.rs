use super::{Key, catalog, intent::intents, observe, workflow::workflow};
use crate::{BTreeMap, BTreeSet, Graph, Value, hash, json};

fn split(ranks: &[usize], workers: usize) -> Option<Vec<Vec<usize>>> {
    if !(1..=32).contains(&workers) {
        return None;
    }
    let c = catalog();
    let mut owned = BTreeMap::new();
    let mut lanes = vec![Vec::new(); workers];
    for &i in ranks {
        let family = c.items[&c.order[i]].family;
        let slot = *owned
            .entry(family)
            .or_insert_with(|| (0..workers).min_by_key(|&j| lanes[j].len()).unwrap());
        lanes[slot].push(i);
    }
    Some(lanes)
}

impl Graph {
    pub(super) fn tests_for<'a>(&'a self, id: &str) -> impl Iterator<Item = &'a str> {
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
        if key == "pins" {
            let mut links = BTreeMap::<_, BTreeSet<_>>::new();
            for &i in &b.ranks {
                for n in self.inputs_for(c.items[&c.order[i]].family)? {
                    links.entry(n.split_once('#')?.0).or_default().insert(n);
                }
            }
            out.push(json!(["mismatch", observe::pins(self).ok()?]));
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
        let slots = split(&b.ranks, workers as usize)?;
        let mut ticket = hash(&serde_json::to_vec(&("work/1", &self.epoch, &slots)).ok()?);
        ticket.truncate(32);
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
            "pins":skew,"merge":false,"authority":[]}),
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
            let slots = split(&ranks, n).unwrap();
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
        assert!(split(&ranks, 0).is_none());
        assert!(split(&ranks, 33).is_none());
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
