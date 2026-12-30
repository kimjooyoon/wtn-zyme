use super::{Index, Value, cards::Card, json, plan::MAX_SPREAD_BP, score::Cost};

pub(crate) const FILE: &str = "wtn-zyme/source/src/advance/repeat/limits.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/replica_limits.smt2",
    include_bytes!("../../../../proof/ledger/replica_limits.smt2"),
);
const METRICS: [&str; 2] = ["elapsed_ns", "peak_B"];
const TARGET: u128 = 1000;
const _: () = assert!(MAX_SPREAD_BP == 300 && TARGET == 1000);

pub(super) fn primary(part: &str) -> bool {
    !["_128", "_split", "_112", "_127"]
        .into_iter()
        .any(|s| part.ends_with(s))
}

impl Cost {
    fn excludes(&self, i: usize) -> bool {
        u128::from(self.bounds[i + 2].stats[4]) * TARGET > u128::from(self.bounds[i].stats[0])
    }

    fn witnesses(&self, part: &str, rows: &mut Vec<Value>) {
        for (i, metric) in METRICS.into_iter().enumerate() {
            let before = &self.bounds[i];
            let after = &self.bounds[i + 2];
            if primary(part) && self.excludes(i) {
                rows.push(json!([
                    part,
                    metric,
                    "excludes_1000x",
                    [before.stats[0], before.extremes[0]],
                    [after.stats[4], after.extremes[1]]
                ]));
            }
            for (name, b) in [("ref", before), ("after", after)] {
                if b.stats[5] > MAX_SPREAD_BP {
                    rows.push(json!([
                        part,
                        metric,
                        "spread",
                        name,
                        [b.stats[0], b.extremes[0]],
                        [b.stats[4], b.extremes[1]]
                    ]));
                }
            }
        }
    }
}

impl Card {
    fn excluded(&self) -> Option<[bool; 2]> {
        let mut measured = false;
        let mut veto = [false; 2];
        for (part, c) in &self.costs {
            if primary(part) {
                measured = true;
                for (i, bit) in veto.iter_mut().enumerate() {
                    *bit |= c.excludes(i)
                }
            }
        }
        measured.then_some(veto)
    }
    pub fn thousand(&self) -> [bool; 2] {
        if self.reason().is_none()
            && let Some(bits) = self.excluded()
        {
            bits.map(|x| !x)
        } else {
            [false; 2]
        }
    }
    fn unstable(&self) -> bool {
        self.costs
            .iter()
            .any(|(_, m)| m.bounds.iter().any(|b| b.stats[5] > MAX_SPREAD_BP))
    }
}

impl Index {
    pub(super) fn limits(&self, sets: [&str; 3], args: &[Value]) -> Option<Vec<Value>> {
        let mut out = vec![json!([
            "fixed_observations",
            "append_only",
            "no_promotion",
            ["work", ["replicate", "images"]]
        ])];
        if args.is_empty() {
            out.push(json!(["proof", PROOF.0, crate::hash(PROOF.1)]));
            out.push(json!([
                "set",
                "tasks",
                "unpaired",
                "spread_exceeded",
                "1000x_excluded_ns_B"
            ]));
            for (name, cards) in sets.into_iter().zip(&self.series) {
                let mut n = 0;
                let mut unstable = 0;
                let mut excluded = [0usize; 2];
                for c in cards.values() {
                    if let Some(bits) = c.excluded() {
                        n += 1;
                        unstable += usize::from(c.unstable());
                        for i in 0..2 {
                            excluded[i] += usize::from(bits[i]);
                        }
                    }
                }
                out.push(json!([
                    name,
                    cards.len(),
                    cards.len() - n,
                    unstable,
                    excluded
                ]));
            }
            out.push(json!(["work", ["replicate", "limits", "set", "id"]]));
            return Some(out);
        }
        let (kind, rest) = args.split_first()?;
        let set = &self.series[sets.iter().position(|s| *s == kind)?];
        match rest {
            [] => {
                out.push(json!([
                    "id",
                    "1000x_excluded_ns_B",
                    "spread_exceeded",
                    "hold"
                ]));
                for (id, c) in set {
                    out.push(json!([id, c.excluded(), c.unstable(), c.reason()]));
                }
            }
            [id] => {
                let c = set.get(id.as_str()?)?;
                out.push(json!([kind, id, c.excluded(), c.reason()]));
                if !c.costs.is_empty() {
                    out.push(json!([
                        "value_[run0,pair0]",
                        "excludes_1000x:ref_min,after_max",
                        "spread:min,max",
                        MAX_SPREAD_BP
                    ]));
                    for (part, m) in &c.costs {
                        m.witnesses(part, &mut out);
                    }
                }
            }
            _ => return None,
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests;
