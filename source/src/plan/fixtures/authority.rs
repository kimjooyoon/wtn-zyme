use super::Probe;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

mod delivery;
mod evidence;
mod grants;

const READERS: [(u8, bool); 4] = [(1, true), (2, true), (0, false), (3, false)];

struct Task(&'static str, &'static str);

impl Task {
    fn add(&self, cases: &mut Vec<Probe>, args: Value, want: Value) {
        cases.push(Probe {
            id: self.0,
            op: self.1,
            args,
            want,
        });
    }
}

fn sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub(super) fn cases() -> Vec<Probe> {
    let mut cases = Vec::new();
    delivery::add(&mut cases);
    grants::add(&mut cases);
    evidence::add(&mut cases);
    cases
}

#[test]
fn distinct_authority_workloads() {
    use std::collections::{BTreeMap, BTreeSet};
    let mut inputs = BTreeMap::<_, BTreeSet<_>>::new();
    let mut protocols = BTreeSet::new();
    for probe in cases() {
        assert!(probe.args.is_array());
        let row = serde_json::to_vec(&probe.args).unwrap();
        assert!(
            inputs.entry(probe.op).or_default().insert(row),
            "{}",
            probe.id
        );
        if probe.op == "body_mode" {
            protocols.insert(probe.args[0][0].as_str().unwrap().to_owned());
        }
    }
    assert_eq!(inputs.len(), 30);
    assert_eq!(protocols.len(), 2);
    for op in [
        "body_bind",
        "body_decode",
        "body_compare",
        "body_review",
        "body_changes",
        "body_route",
    ] {
        assert_eq!(inputs[op].len(), 384, "{op}");
    }
}
