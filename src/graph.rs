use crate::{Op, R, check_policy};
use serde_json::{Value, json};

#[derive(Clone)]
pub(super) struct Graph {
    pub(super) code: Vec<Op>,
    pub(super) roots: Vec<[usize; 3]>,
    labels: Vec<[u8; 2]>,
    effects: u8,
    pub(super) arity: usize,
}

fn roles(tag: usize) -> &'static [u8] {
    match tag {
        1 => &[3, 3],
        2 | 3 | 8 => &[3],
        4 => &[2],
        5 => &[2, 2],
        6 => &[2, 5],
        7 => &[5],
        _ => &[],
    }
}

impl Graph {
    pub(super) fn checked(
        code: Vec<Op>,
        roots: Vec<[usize; 3]>,
        reads: &[String],
        pool: &[Vec<u8>],
    ) -> R<Self> {
        let mut labels: Vec<[u8; 2]> = Vec::with_capacity(code.len() + roots.len());
        let mut used = vec![false; code.len()];
        let mut query = 0;
        let mut arity = 0;
        for (id, &Op(op, a, b)) in code.iter().enumerate() {
            let bad = (23, id);
            let label = match op {
                1 if b == 0 => [1, 0],
                10 if a <= 255 && b == 0 => {
                    arity = arity.max(a as usize + 1);
                    [1, 0]
                }
                16..=18 if a == query as u64 && b == 0 => {
                    let q = reads.get(query).ok_or(bad)?;
                    if !match op {
                        16 => q.strip_prefix("balance ").is_some_and(crate::symbol),
                        17 => q.strip_prefix("offers ").is_some_and(crate::symbol),
                        _ => q == "phase_totals",
                    } {
                        return Err(bad);
                    }
                    query += 1;
                    [1, 1]
                }
                32..=46 => {
                    let [l, r, t] = crate::signature(op).ok_or(bad)?;
                    let mut effect = 0;
                    for (index, expected) in [(a, l), (u64::from(b), r)] {
                        let i = usize::try_from(index).map_err(|_| bad)?;
                        let &[ty, e] = labels.get(i).ok_or(bad)?;
                        if ty != expected {
                            return Err(bad);
                        }
                        used[i] = true;
                        effect |= e;
                    }
                    [t, effect]
                }
                _ => return Err(bad),
            };
            labels.push(label);
        }
        let mut cursor = 0;
        let mut effects = 0;
        for (k, &[tag, i, p]) in roots.iter().enumerate() {
            let bad = (23, code.len() + k);
            let mut label = sink(tag).ok_or(bad)?;
            if tag != 2 {
                if i >= code.len() || labels[i][0] != if matches!(tag, 1 | 9) { 4 } else { 1 } {
                    return Err(bad);
                }
                label[1] |= labels[i][1];
                used[i] = true;
            } else if i != 0 {
                return Err(bad);
            }
            if p != if matches!(tag, 0 | 9) { 0 } else { cursor } {
                return Err(bad);
            }
            for &role in roles(tag) {
                let data = pool.get(cursor).ok_or(bad)?;
                match role {
                    2 => {
                        let s = std::str::from_utf8(data).map_err(|_| bad)?;
                        if !crate::symbol(s) {
                            return Err(bad);
                        }
                    }
                    5 => check_policy(data, bad.1)?,
                    _ => (),
                }
                cursor += 1;
            }
            effects |= label[1];
            labels.push(label);
        }
        if roots.is_empty() || query != reads.len() || cursor != pool.len() || used.contains(&false)
        {
            return Err((23, labels.len()));
        }
        Ok(Self {
            code,
            roots,
            labels,
            effects,
            arity,
        })
    }
    pub(super) fn effects(&self) -> u8 {
        self.effects
    }
    pub(super) fn export(&self, reads: &[String], pool: &[Vec<u8>]) -> Value {
        let mut nodes = Vec::new();
        for q in reads {
            nodes.push(json!([0, 0, 8, 1, q, []]))
        }
        for &[tag, _, p] in &self.roots {
            for (k, &role) in roles(tag).iter().enumerate() {
                nodes.push(json!([1, 0, role, 0, pool[p + k], []]))
            }
        }
        let base = nodes.len();
        for (id, &Op(op, a, b)) in self.code.iter().enumerate() {
            let [ty, e] = self.labels[id];
            let (imm, edges) = match op {
                1 | 10 => (a, json!([])),
                16..=18 => (0, json!([a])),
                _ => (0, json!([base + a as usize, base + b as usize])),
            };
            nodes.push(json!([2, op, ty, e, imm, edges]));
        }
        let start = nodes.len();
        for (k, &[tag, i, p]) in self.roots.iter().enumerate() {
            let [ty, e] = self.labels[self.code.len() + k];
            let mut edges = vec![];
            if tag != 2 {
                edges.push(base + i)
            }
            for j in 0..roles(tag).len() {
                edges.push(reads.len() + p + j)
            }
            nodes.push(json!([3, tag, ty, e, 0, edges]));
        }
        json!([
            1,
            self.effects,
            nodes,
            (start..nodes.len()).collect::<Vec<_>>()
        ])
    }
}

pub(super) fn sink(tag: usize) -> Option<[u8; 2]> {
    Some(match tag {
        0 => [1, 0],
        1 | 3 => [3, 2],
        2 => [6, 64],
        4 => [7, 4],
        5 => [7, 8],
        6 => [7, 55],
        7 => [3, 18],
        8 => [9, 130],
        9 => [4, 0],
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_graphs() {
        for (ops, root) in [
            (vec![Op(32, 0, 0)], [0, 0, 0]),
            (vec![Op(1, 3, 0), Op(35, 0, 0)], [0, 1, 0]),
            (vec![Op(16, 0, 0)], [0, 0, 0]),
            (vec![Op(1, 1, 0)], [4, 0, 0]),
            (vec![Op(1, 2, 0), Op(1, 3, 0)], [0, 0, 0]),
        ] {
            assert!(Graph::checked(ops, vec![root], &[], &[]).is_err())
        }
    }
}
