use super::{
    Key, catalog,
    workflow::{Workflow, workflow},
};
use crate::{Graph, Value, json};

#[derive(Clone, Copy)]
pub enum Measure {
    Calls,
    Input,
    Time,
    Peak,
    Errors,
}

pub const FIELDS: [Key; 5] = [
    "calls",
    "input_bytes",
    "elapsed_ns",
    "peak_bytes",
    "decision_errors",
];
pub const FLOOR: u64 = 300;
pub const PAGE: u64 = 4096;

impl Measure {
    pub(super) fn improves(self, a: &[u64; 5], b: &[u64; 5]) -> bool {
        let (before, after) = (a[self as usize], b[self as usize]);
        if after >= before {
            return false;
        }
        match self {
            Self::Calls | Self::Errors => true,
            Self::Input if after.div_ceil(PAGE) < before.div_ceil(PAGE) => true,
            _ => u128::from(before - after) * 10000 > u128::from(before) * u128::from(FLOOR),
        }
    }
    pub(super) fn field(self) -> Key {
        FIELDS[self as usize]
    }
}

impl Workflow {
    pub fn gains(&self) -> Vec<Key> {
        self.benefits.iter().map(|m| m.field()).collect()
    }
    pub fn gained(&self, a: &[u64; 5], b: &[u64; 5]) -> Vec<Key> {
        self.benefits
            .iter()
            .filter(|m| m.improves(a, b))
            .map(|m| m.field())
            .collect()
    }
}

pub fn expected(id: &str) -> &'static Workflow {
    workflow(catalog().items[id].family)
}

impl Graph {
    pub fn worth(&self, key: &Value) -> Option<Vec<Value>> {
        let id = key.as_str()?;
        let target = catalog().items.get(id)?;
        let w = workflow(target.family);
        let rule = &super::intent::intents()[target.family];
        let mut rows = vec![
            json!([id, self.inventory.state(id), w.id]),
            json!(["decision", rule.decision, rule.gain]),
            json!(["baseline", rule.reference]),
            json!(["lower_any", w.gains()]),
            json!(["never_higher", FIELDS]),
            json!(["reject", target.reject]),
            json!(["measure", target.check]),
        ];
        if let Some(hit) = self
            .data
            .defs
            .get(id)
            .and_then(|d| d.iter().find(|(file, _, _)| file.ends_with("_map.rs")))
        {
            rows.push(json!(["design", hit]));
        }
        if let Some(e) = self.inventory.observed.get(id) {
            rows.push(json!(["observed", e]));
        } else {
            rows.push(json!(["observed", null]));
        }
        if let Some(trial) = self.trials.get(id) {
            rows.extend(super::trials::detail(trial));
            if trial["profile"].get("spread").is_some() {
                rows.push(json!(["work", ["spread", id]]));
            }
        }
        Some(rows)
    }
}

#[test]
fn the_gain_has_to_match_the_decision() {
    let usage = workflow("wtn-zyme#consumption_check");
    let a = [3, 10000, 100, 1000, 1];
    assert!(usage.gained(&a, &[1, 32, 10, 100, 1]).is_empty());
    assert_eq!(
        usage.gained(&a, &[3, 10000, 100, 1000, 0]),
        vec!["decision_errors"]
    );
    assert!(!Measure::Time.improves(&a, &[3, 10000, 97, 1000, 1]));
    assert!(Measure::Time.improves(&a, &[3, 10000, 96, 1000, 1]));
    assert!(Measure::Input.improves(&[0, 4097, 1, 1, 0], &[0, 4096, 1, 1, 0]));
    assert!(!Measure::Input.improves(&a, &[3, 9999, 100, 1000, 1]));
}

pub fn reject(id: &str, a: &[u64; 5], b: &[u64; 5]) -> Option<Key> {
    if b[4] != 0 || b.iter().zip(a).any(|(after, before)| after > before) {
        Some("regression")
    } else if expected(id).gained(a, b).is_empty() {
        Some("no_benefit")
    } else {
        None
    }
}

pub fn forecast(key: &Value) -> Option<Vec<Value>> {
    let [id, left, right] = key.as_array()?.as_slice() else {
        return None;
    };
    let id = id.as_str()?;
    let leaf = catalog().items.get(id)?;
    let w = workflow(leaf.family);
    if left.as_array()?.len() == 3 && right.as_array()?.len() == 3 {
        return super::screen::forecast(id, left, right);
    }
    let a = super::status::cost(left).ok()?;
    let b = super::status::cost(right).ok()?;
    let higher: Vec<_> = FIELDS
        .iter()
        .enumerate()
        .filter_map(|(i, k)| (a[i] < b[i]).then_some(*k))
        .collect();
    Some(vec![
        json!({"outcome":w.id,"hypothetical":true,"promote":false,"reject":reject(id,&a,&b)}),
        json!(["lower_required", w.gains()]),
        json!(["gained", w.gained(&a, &b)]),
        json!(["higher", higher]),
    ])
}

#[test]
fn numeric_guess_cannot_confirm_delivery() {
    let id = "wtn-zyme#recovery_step.receipt_scope_match";
    for (value, reason) in [
        (json!([1, 64, 100, 1024, 0]), Value::Null),
        (json!([2, 64, 50, 1024, 0]), json!("no_benefit")),
        (json!([1, 64, 50, 1025, 0]), json!("regression")),
    ] {
        let out = forecast(&json!([id, [2, 64, 100, 1024, 0], value])).unwrap();
        assert_eq!(out[0]["reject"], reason);
        assert_eq!(out[0]["promote"], false);
    }
}
