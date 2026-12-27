use super::Probe;
use serde_json::Value;

mod consumption;
mod crash;
mod feedback;
mod recovery;

fn probe(id: &'static str, op: &'static str, args: Value, want: Value) -> Probe {
    Probe { id, op, args, want }
}

fn digest(value: Value) -> String {
    crate::hash(&serde_json::to_vec(&value).unwrap())
}

pub(super) fn cases() -> Vec<Probe> {
    let mut cases = recovery::cases();
    cases.extend(consumption::cases());
    cases.extend(feedback::cases());
    cases.extend(crash::cases());
    cases
}
