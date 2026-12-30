use super::super::benefit::{Measure, expected};
use super::{BTreeMap, BTreeSet, Batch, Fixed, Value, close, counts, json, screen};

pub(super) fn ceilings(id: &str, a: Fixed, b: Fixed) -> Vec<Fixed> {
    let cap = [a[0].min(b[0]), a[1].min(b[1]), 0];
    if screen::reject(id, a, cap).is_none() {
        return vec![cap];
    }
    let mut out = Vec::new();
    for &m in expected(id).benefits {
        let k = match m {
            Measure::Calls => 0,
            Measure::Input => 1,
            _ => continue,
        };
        if let Some(max) = screen::limit(m, a).as_u64() {
            let mut cost = cap;
            cost[k] = max;
            out.push(cost);
        }
    }
    out
}

fn covers(a: Fixed, b: Fixed) -> bool {
    a.into_iter().zip(b).all(|(a, b)| a <= b)
}

impl Batch {
    pub(super) fn repair(&self) -> Vec<Value> {
        let mut out = vec![
            json!(["pin", self.pin]),
            json!([
                "hypothetical",
                "max_inclusive",
                "dispatch",
                false,
                "promote",
                false
            ]),
            json!(["try", "pin", "offer_rows", "calls_bytes_errors"]),
        ];
        for (i, t) in self.tasks.iter().enumerate() {
            if self.closed[i] == 4 || t.basis.is_none() || t.level == 3 {
                out.push(json!([
                    "hold",
                    t.rank,
                    if self.closed[i] == 4 {
                        "missing"
                    } else {
                        t.step()
                    }
                ]));
            } else if t.level > 0
                && let Some((a, b)) = t.basis
            {
                for cost in ceilings(t.id, a, b) {
                    out.push(json!(["offer", [t.rank, cost]]));
                }
            }
        }
        out
    }
    pub(super) fn plan(&self, keys: &[Value]) -> Option<Vec<Value>> {
        let mut used = vec![false; self.tasks.len()];
        for k in keys {
            used[self.position(k)?] = true;
        }
        let roots = used.iter().filter(|&&x| x).count();
        for i in (0..used.len()).rev() {
            if used[i] {
                for &p in &self.tasks[i].requires {
                    used[p] = true;
                }
            }
        }
        let count = used.iter().filter(|&&x| x).count();
        let blocked = used
            .iter()
            .zip(&self.closed)
            .filter(|(yes, k)| **yes && **k > 0)
            .count();
        let mut out = vec![
            json!(["roots", roots, "unique", count, "retime_blocked", blocked]),
            json!(["uncertified", "dispatch", false, "promote", false]),
        ];
        for (i, t) in self.tasks.iter().enumerate() {
            if used[i] {
                out.push(t.row(self.closed[i]));
            }
        }
        Some(out)
    }

    pub(super) fn select(&self, offers: &[Value]) -> Option<Vec<Value>> {
        let mut by_task = BTreeMap::<usize, Vec<(usize, Fixed)>>::new();
        let mut accepted = BTreeSet::new();
        let mut report = Vec::with_capacity(offers.len());
        for (i, row) in offers.iter().enumerate() {
            let [key, estimate] = row.as_array()?.as_slice() else {
                return None;
            };
            let idx = self.position(key)?;
            let t = &self.tasks[idx];
            let cost = serde_json::from_value::<Fixed>(estimate.clone()).ok()?;
            let why = if let Some((a, _)) = t.basis {
                screen::reject(t.id, a, cost)
            } else {
                Some("unknown_reference")
            };
            report.push(json!([i, t.rank, why]));
            if why.is_none() {
                by_task.entry(idx).or_default().push((i, cost));
                accepted.insert(t.rank);
            }
        }
        let proposed = close(&self.tasks, &accepted);
        for (idx, group) in by_task {
            let t = &self.tasks[idx];
            for &(i, cost) in &group {
                let better = group
                    .iter()
                    .filter(|&&(j, other)| (other != cost || j < i) && covers(other, cost))
                    .min_by_key(|&&(j, other)| (other, j));
                report[i] = if let Some((j, _)) = better {
                    json!([i, t.rank, "covered_by", j])
                } else {
                    json!([i, t.rank, "frontier", proposed[idx] == 0])
                };
            }
        }
        let mut out = vec![
            json!(["hypothetical", "dispatch", false, "promote", false]),
            json!([
                "retime_upper",
                counts(self.closed.iter().copied())[0],
                counts(proposed.into_iter())[0]
            ]),
            json!([
                "offer0",
                "rank1",
                "fixed_only",
                "deps_possible_or_dominator0"
            ]),
        ];
        out.extend(report);
        Some(out)
    }
}
