use crate::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) type Id = u64;
pub(crate) type Ids = BTreeSet<Id>;
pub(crate) const LIMIT: usize = 64;
pub(crate) const MAX: u64 = 1_000_000_000;

pub(crate) fn list(v: &Value, max: usize) -> Option<&[Value]> {
    v.as_array().map(Vec::as_slice).filter(|r| r.len() <= max)
}

pub(crate) fn row<const N: usize>(v: &Value) -> Option<&[Value; N]> {
    v.as_array()?.as_slice().try_into().ok()
}

pub(crate) fn nat(v: &Value) -> Option<u64> {
    v.as_u64().filter(|&n| n <= MAX)
}

pub(crate) fn id(v: &Value) -> Option<Id> {
    nat(v).filter(|&n| n > 0)
}

pub(crate) fn ids(v: &Value) -> Option<Ids> {
    let mut keys = Ids::new();
    for item in list(v, LIMIT)? {
        if !keys.insert(id(item)?) {
            return None;
        }
    }
    Some(keys)
}

pub(crate) fn hex(v: &Value, n: usize) -> Option<&str> {
    v.as_str().filter(|s| {
        s.len() == n
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    })
}

pub(crate) fn atom(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| {
        (1..=64).contains(&s.len())
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_./=+".contains(&b))
    })
}

#[derive(Default)]
pub(crate) struct Dag {
    pub(crate) deps: BTreeMap<Id, Vec<Id>>,
    edges: usize,
}

pub(crate) type BadEdge = (&'static str, Id, Id);

impl Dag {
    pub(crate) fn add(&mut self, node: Id, parents: &Value) -> Option<()> {
        let parents = list(parents, LIMIT)?
            .iter()
            .map(id)
            .collect::<Option<Vec<_>>>()?;
        self.edges += parents.len();
        if self.deps.len() >= LIMIT
            || self.edges > 256
            || parents.iter().collect::<BTreeSet<_>>().len() != parents.len()
            || self.deps.insert(node, parents).is_some()
        {
            return None;
        }
        Some(())
    }

    pub(crate) fn load(v: &Value) -> Option<Self> {
        let mut dag = Self::default();
        for node in list(v, LIMIT)? {
            let [key, parents] = row(node)?;
            dag.add(id(key)?, parents)?;
        }
        (!dag.deps.is_empty()).then_some(dag)
    }

    fn visit(
        &self,
        from: Id,
        node: Id,
        path: &mut Ids,
        order: &mut Vec<Id>,
    ) -> Result<(), BadEdge> {
        if order.contains(&node) {
            return Ok(());
        }
        if !path.insert(node) {
            return Err(("cycle", from, node));
        }
        let parents = self.deps.get(&node).ok_or(("missing", from, node))?;
        for &parent in parents {
            self.visit(node, parent, path, order)?;
        }
        path.remove(&node);
        order.push(node);
        Ok(())
    }

    pub(crate) fn order(&self, root: Option<Id>) -> Result<Vec<Id>, BadEdge> {
        let mut order = Vec::new();
        let mut path = Ids::new();
        if let Some(node) = root {
            self.visit(node, node, &mut path, &mut order)?;
        } else {
            for &node in self.deps.keys() {
                self.visit(node, node, &mut path, &mut order)?;
            }
        }
        Ok(order)
    }

    pub(crate) fn subset(&self, v: &Value) -> Option<Ids> {
        let set = ids(v)?;
        set.iter().all(|k| self.deps.contains_key(k)).then_some(set)
    }
}
