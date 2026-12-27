use super::{catalog, workflow::workflow};
use crate::{BTreeMap, BTreeSet, Graph, Value, json};

fn limit(total: usize, remaining: usize, partial: usize) -> (&'static str, usize) {
    if remaining == 0 {
        ("idle", 0)
    } else if remaining * 10 >= total * 3 {
        ("bulk", remaining.div_ceil(5))
    } else {
        ("checkpoint", partial)
    }
}

pub(crate) struct Batch {
    pub ranks: Vec<usize>,
    pub summary: Value,
}

pub(super) fn select(done: impl Fn(&str) -> bool, live: impl Fn(&str) -> bool) -> Batch {
    let c = catalog();
    let total = c.order.len();
    let mut ranks: Vec<_> = c
        .order
        .iter()
        .enumerate()
        .filter_map(|(i, k)| (!done(k)).then_some(i))
        .collect();
    let remaining = ranks.len();
    let partial = ranks.first().map_or(0, |&first| {
        let end = super::status::ranks(super::workflow::tranche(first, total))
            .unwrap()
            .end;
        ranks.partition_point(|&i| i < end)
    });
    let (mode, minimum) = limit(total, remaining, partial);
    let mut size = minimum;
    if mode == "bulk" {
        let family = |i: usize| c.items[&c.order[ranks[i]]].family;
        while size < remaining && family(size) == family(size - 1) {
            size += 1;
        }
    }
    ranks.truncate(size);
    let through = ranks.last().map_or(0, |i| i + 1);
    let prepared = ranks.iter().filter(|&&i| live(&c.order[i])).count();
    let action = if size == 0 {
        "idle"
    } else if prepared < size {
        "collect"
    } else {
        "check"
    };
    Batch {
        ranks,
        summary: json!({"mode":mode,"remaining":remaining,"minimum":minimum,"size":size,"through":through,
        "prepared":prepared,"missing":size-prepared,"action":action}),
    }
}

impl Graph {
    pub(crate) fn pending_batch(&self) -> Batch {
        select(
            |id| self.inventory.verified.contains(id),
            |id| self.inventory.live.contains_key(id),
        )
    }

    pub fn batch_rows(&self, key: &Value) -> Option<Vec<Value>> {
        let batch = self.pending_batch();
        let c = catalog();
        let mut out = vec![];
        match key.as_str()? {
            "" => out.push(batch.summary),
            "evidence" => return Some(crate::report::rows(self, false)),
            "costs" => return Some(crate::report::rows(self, true)),
            "period" => return Some(crate::report::prefix::rows(self)),
            "retained" => return Some(crate::report::retained::rows(self)),
            "coverage" => return Some(super::fixtures::rows(self)),
            key @ ("bundle" | "stream") => return Some(crate::report::bundle::rows(self, key)),
            key @ ("fold" | "cycle") => return Some(crate::report::fold::rows(self, key)),
            "schedule" => {
                let mut accepted = self.inventory.verified.clone();
                let mut wave = batch;
                while !wave.ranks.is_empty() {
                    let s = &wave.summary;
                    out.push(json!([
                        "if_accepted",
                        s["remaining"],
                        s["minimum"],
                        s["size"],
                        s["through"],
                        s["mode"]
                    ]));
                    accepted.extend(wave.ranks.iter().map(|&i| c.order[i].clone()));
                    wave = select(|id| accepted.contains(id), |_| false);
                }
            }
            "groups" => {
                let mut groups = BTreeMap::new();
                for &i in &batch.ranks {
                    let k = &c.order[i];
                    let f = c.items[k].family;
                    let (_, end, count, missing) = groups.entry(f).or_insert((i + 1, 0, 0, 0));
                    *end = i + 1;
                    *count += 1;
                    *missing += usize::from(!self.inventory.live.contains_key(k));
                }
                for (f, (a, b, n, missing)) in groups {
                    out.push(json!([a, b, f, workflow(f).id, n, missing]));
                }
                out.sort_by_key(|row| row[0].as_u64());
            }
            "items" | "missing" => {
                for i in batch.ranks {
                    let k = &c.order[i];
                    let state = self.inventory.state(k);
                    if key == "items" || state == "planned" {
                        out.push(json!([i + 1, k, state, c.items[k].after]));
                    }
                }
            }
            "checks" => {
                let selected: BTreeSet<_> = batch.ranks.iter().map(|&i| &c.order[i]).collect();
                let mut paths = BTreeMap::new();
                for (k, r, path) in &self.data.edges {
                    if selected.contains(k)
                        && matches!(r.as_str(), "checked_by" | "test")
                        && path.starts_with("wtn-zyme/tests/")
                        && self.data.files.contains(path)
                    {
                        paths.entry(path).or_insert_with(BTreeSet::new).insert(k);
                    }
                }
                for (path, ids) in paths {
                    out.push(json!([path, ids.len()]));
                }
            }
            _ => return None,
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inclusive_boundary_rounded_up_and_checkpoint_tail() {
        assert_eq!(limit(10, 3, 2), ("bulk", 1));
        assert_eq!(limit(100, 30, 10), ("bulk", 6));
        assert_eq!(limit(100, 29, 9), ("checkpoint", 9));
        assert_eq!(limit(542, 542, 55), ("bulk", 109));
        assert_eq!(limit(542, 163, 1), ("bulk", 33));
        assert_eq!(limit(542, 162, 1), ("checkpoint", 1));
        assert_eq!(limit(542, 0, 0), ("idle", 0));
        for n in 1..=1024usize {
            for r in 1..=n {
                let (mode, count) = limit(n, r, 1);
                assert!(count >= 1 && count <= r);
                if mode == "bulk" {
                    assert!(10 * r >= 3 * n && 5 * count >= r && 5 * (count - 1) < r);
                } else {
                    assert!(10 * r < 3 * n && count == 1);
                }
            }
        }
    }

    #[test]
    fn exact_grouping_partial_build_and_no_credit_before_verification() {
        let c = catalog();
        let mut g = Graph::default();
        let first = g.pending_batch();
        let forecast = g.batch_rows(&json!("schedule")).unwrap();
        assert!(forecast.len() < 10);
        assert_eq!(
            forecast.iter().map(|v| v[3].as_u64().unwrap()).sum::<u64>(),
            c.order.len() as u64
        );
        assert!(g.inventory.verified.is_empty());
        let n = first.ranks.len();
        assert!(n >= c.order.len().div_ceil(5));
        assert_eq!(first.summary["action"], "collect");
        for k in &c.order[..n - 1] {
            g.inventory.live.insert(k.clone(), "wire".into());
        }
        let s = g.ask(&json!(["batch", "", 512])).unwrap();
        assert_eq!(s[3][0]["action"], "collect");
        assert_eq!(s[3][0]["missing"], 1);
        assert_eq!(g.ask(&json!(["batch", "missing"])).unwrap()[1], 1);
        assert_eq!(
            g.ask(&json!(["find",{"batch":"active","state":"planned"}]))
                .unwrap()[1],
            1
        );
        assert!(g.ask(&json!(["batch", "start"])).is_none());
        assert!(g.ask(&json!(["find",{"batch":n}])).is_none());
        g.inventory
            .live
            .insert(c.order[n - 1].clone(), "wire".into());
        assert_eq!(g.pending_batch().summary["action"], "check");
        assert_eq!(g.ask(&json!(["milestones"])).unwrap()[3][0]["done"], 0);
        let rows = g.batch_rows(&json!("groups")).unwrap();
        assert_eq!(
            rows.iter().map(|r| r[4].as_u64().unwrap()).sum::<u64>(),
            n as u64
        );
        assert_eq!(g.ask(&json!(["batch", "items"])).unwrap()[1], n);
        let path = "wtn-zyme/tests/combined.rs";
        g.data.files.insert(path.to_owned());
        for id in &c.order[..n] {
            g.data.link(id, "checked_by", path);
            g.data.link(id, "test", path);
        }
        assert_eq!(
            g.batch_rows(&json!("checks")).unwrap(),
            vec![json!([path, n])]
        );
    }

    #[test]
    fn holes_tail_and_repeated_handoffs_never_double_count() {
        let c = catalog();
        let mut g = Graph::default();
        for (i, id) in c.order.iter().enumerate() {
            if i % 7 == 3 {
                g.inventory.verified.insert(id.clone());
            }
        }
        let mut rounds = 0;
        loop {
            let b = g.pending_batch();
            let remaining = c.order.len() - g.inventory.verified.len();
            if remaining == 0 {
                assert_eq!(b.summary["action"], "idle");
                assert!(b.ranks.is_empty());
                break;
            }
            let all: Vec<_> = c
                .order
                .iter()
                .enumerate()
                .filter_map(|(i, id)| (!g.inventory.verified.contains(id)).then_some(i))
                .collect();
            assert_eq!(b.ranks, all[..b.ranks.len()]);
            if 10 * remaining >= 3 * c.order.len() {
                assert!(5 * b.ranks.len() >= remaining);
                if let Some(&next) = all.get(b.ranks.len()) {
                    let last = *b.ranks.last().unwrap();
                    assert_ne!(
                        c.items[&c.order[next]].family,
                        c.items[&c.order[last]].family
                    );
                }
            } else {
                let active = g.active().unwrap().1;
                assert!(b.ranks.iter().all(|i| active.contains(i)));
            }
            assert!(!b.ranks.is_empty());
            for i in b.ranks {
                assert!(g.inventory.verified.insert(c.order[i].clone()));
            }
            rounds += 1;
        }
        assert!(rounds < 10);
    }
}
