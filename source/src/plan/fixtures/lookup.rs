use super::Probe;
use serde_json::{Value, json};

mod delivery;
mod delta;
mod index;
mod readers;

fn probe(id: &'static str, op: &'static str, args: Value, want: Value) -> Probe {
    Probe { id, op, args, want }
}

fn digest(v: &Value) -> String {
    crate::hash(&serde_json::to_vec(v).unwrap())
}

fn graph() -> Value {
    json!([
        [[1, 11, 1], [2, 12, 0], [3, 13, 0], [4, 14, 2], [5, 15, 4]],
        [
            [3, "call", 4],
            [2, "alias", 3],
            [3, "call", 1],
            [1, "call", 2]
        ]
    ])
}

pub(super) fn cases() -> Vec<Probe> {
    let mut probes = index::cases();
    probes.extend(delta::cases());
    probes.extend(delivery::cases());
    probes.extend(readers::cases());
    probes
}
