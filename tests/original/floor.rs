use super::original as gates;
mod locked {
    pub(super) mod rule {
        include!("floor_rule.rs");
    }
}

pub fn status([op, present, same, checkpoint, state, parent, h, r, nh, nr]: [u64; 10]) -> u64 {
    use locked::rule::{Check, Predecessor, compare};
    if [present, same, checkpoint, state, parent]
        .iter()
        .any(|&bit| bit > 1)
    {
        return 0;
    }
    let found = present == 1;
    let facts = match op {
        0 => Check::Init(found),
        1 => Check::Read(found.then_some(same == 1)),
        2 => Check::Advance(found.then_some(Predecessor {
            checkpoint: checkpoint == 1,
            state: state == 1,
            parent: parent == 1,
            counters: [h, r, nh, nr],
        })),
        _ => return 0,
    };
    match compare(facts) {
        Err("pq_floor_missing") => 1,
        Err("pq_floor_exists") => 2,
        Err("pq_floor_mismatch") => 3,
        Err("pq_floor_conflict") => 4,
        Ok(()) => 5 + op,
        Err(_) => unreachable!(),
    }
}
