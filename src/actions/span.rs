use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

pub const MAX: usize = 32;

pub fn revision(id: &str) -> bool {
    id.len() == 40
        && id
            .bytes()
            .all(|v| v.is_ascii_digit() || (b'a'..=b'f').contains(&v))
        && id.bytes().any(|v| v != b'0')
}

pub fn select(bounds: &Value, edges: &Value) -> Option<Value> {
    let [base, head] = bounds.as_array()?.as_slice() else {
        return None;
    };
    let (base, head) = (base.as_str()?, head.as_str()?);
    let rows = edges.as_array()?;
    if !(1..=MAX).contains(&rows.len()) || !revision(base) || !revision(head) || base == head {
        return None;
    }
    let mut at = head;
    let mut seen = BTreeSet::from([head]);
    for row in rows {
        let [child, parent] = row.as_array()?.as_slice() else {
            return None;
        };
        let next = parent.as_str()?;
        if child != at || !revision(next) || !seen.insert(next) {
            return None;
        }
        at = next;
    }
    if at != base {
        return None;
    }
    let digest = Sha256::digest(serde_json::to_vec(edges).ok()?);
    Some(json!([
        55,
        8,
        base,
        head,
        rows.len(),
        hex::encode(digest),
        false
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn linear_edges_are_ordered_complete_distinct_and_bounded() {
        let id = |n: usize| format!("{n:040x}");
        let mut edges = vec![];
        for i in 1..=MAX + 1 {
            let bounds = json!([id(i + 1), id(1)]);
            edges.push(json!([id(i), id(i + 1)]));
            let v = json!(edges);
            let result = select(&bounds, &v);
            if i > MAX {
                assert!(result.is_none());
                continue;
            }
            let seal = result.unwrap();
            assert_eq!(seal[4], i);
            assert_eq!(seal[6], false);
            for j in 0..i {
                let mut bad = v.clone();
                bad[j] = json!([id(j + 1), id(j + 2), id(j + 3)]);
                assert!(select(&bounds, &bad).is_none());
                for value in [id(0), id(1), id(1024), "A".repeat(40), "f".repeat(39)] {
                    bad[j] = json!([id(j + 1), value]);
                    assert!(select(&bounds, &bad).is_none());
                }
                bad.as_array_mut().unwrap().remove(j);
                assert!(select(&bounds, &bad).is_none());
            }
        }
    }
}
