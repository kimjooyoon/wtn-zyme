use super::{Agent, EVENTS, FLOW, HOST, JOBS, OPS, R, Value, json, policy};
use crate::link::{bits, ports};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::OnceLock;

mod query;

pub(super) use query::{ask, fallback, shorthand};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Identity,
    Contract,
    Metric,
    Consumer,
    Rule,
    Goal,
    Excluded,
    External,
    Check,
    Call,
    Tool,
    Managed,
    Op,
    Event,
    Type,
    Wire(u8),
    Certified,
    Bridge(u8, u8),
}

use Kind::*;

impl Kind {
    fn exported(self) -> bool {
        matches!(
            self,
            Call | Tool | Managed | Certified | Wire(_) | Bridge(_, _) | Op | Event
        )
    }

    fn key(self) -> &'static str {
        match self {
            Identity => "identity",
            Contract => "contract",
            Metric => "metric",
            Consumer => "consumer",
            Rule => "rule",
            Goal => "goal",
            Excluded => "excluded",
            External => "external",
            Check => "check",
            Call => "call",
            Tool => "tool",
            Managed => "managed",
            Op => "op",
            Event => "event",
            Type => "type",
            Wire(_) => "wire",
            Certified => "certified",
            Bridge(_, _) => "bridge",
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Scope {
    managed: bool,
    profile: bool,
    certified: bool,
    program: bool,
    trainable: bool,
}

impl Scope {
    pub(super) fn new(agent: &Agent, ctx: &super::Context) -> Self {
        let mut scope = Self {
            managed: agent.work.is_some(),
            profile: ctx.profile.is_some(),
            certified: agent.certified,
            program: false,
            trainable: false,
        };
        for rec in &ctx.cache {
            match &rec.retained {
                super::Retained::Program(p) => {
                    scope.program = true;
                    scope.trainable |= !p.examples.is_empty();
                }
                super::Retained::Feedback(_) => scope.trainable = true,
                _ => {}
            }
        }
        scope
    }
}

impl Node {
    fn state(&self, a: Scope) -> &'static str {
        match self.kind {
            Call if self.key == "improve" && !a.trainable => "needs_examples",
            Call if super::needs_program(self.key) && !a.program && self.key != "improve" => {
                "needs_program"
            }
            Wire(63) if !a.profile && matches!(self.key, "claim_profile" | "claim_cause") => {
                "needs_profile"
            }
            Managed if !a.managed => "needs_17",
            Certified if !a.certified => "needs_14_or_15",
            Call | Managed | Certified | Wire(_) | Op | Event | Type => "available",
            Bridge(_, _) => "needs_bridge",
            Identity | Rule | Tool | Check | Contract | Consumer | Metric => "defined",
            _ => self.kind.key(),
        }
    }
}

macro_rules! relations {
    ($($rel:ident => $key:literal),+) => {
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
        pub(super) enum Relation { $($rel),+ }
        impl Relation {
            const ALL: &[Self] = &[$(Self::$rel),+];
            fn key(self) -> &'static str {
                match self { $(Self::$rel => $key),+ }
            }
        }
    };
}

relations! {
    Prioritizes=>"prioritizes", Offers=>"offers", Targets=>"targets", Uses=>"uses",
    Requires=>"requires", Prefers=>"prefers", Fallback=>"fallback", Because=>"because",
    Alternative=>"alternative", CheckedBy=>"checked_by", Input=>"input", Output=>"output",
    Excludes=>"excludes", Delegates=>"delegates", MeasuredBy=>"measured_by", ConsumedBy=>"consumed_by", ComparedAt=>"compared_at"
}

use Relation::*;

type Id = u16;
type Arc = (Relation, Id);

struct Node {
    key: &'static str,
    tags: &'static str,
    kind: Kind,
    out: Vec<Arc>,
    back: Vec<Arc>,
}

#[derive(Default)]
pub(super) struct Graph {
    nodes: BTreeMap<Id, Node>,
    names: BTreeMap<&'static str, Id>,
}

include!("capabilities/registry.rs");
impl Graph {
    fn exact_key(&self, key: &str) -> Option<Id> {
        if !key.contains('#') {
            return self.names.get(key).copied();
        }
        let key = key.strip_prefix("wtn-zyme#")?;
        let id = *self.names.get(key)?;
        self.nodes[&id].kind.exported().then_some(id)
    }
}

impl Agent {
    pub fn source_features() -> R<Vec<(&'static str, &'static str)>> {
        Ok(Graph::get()?
            .nodes
            .values()
            .filter(|n| n.kind.exported())
            .map(|n| (n.key, n.kind.key()))
            .collect())
    }

    pub fn source_relations() -> R<Vec<(&'static str, &'static str, &'static str)>> {
        let g = Graph::get()?;
        Ok(g.nodes
            .values()
            .flat_map(|n| {
                n.out
                    .iter()
                    .map(move |(rel, to)| (n.key, rel.key(), g.nodes[to].key))
            })
            .collect())
    }
}

pub(super) fn exact(value: &Value) -> R<Option<(Id, &'static str)>> {
    let g = Graph::get()?;
    let id = if let Some(key) = value.as_str() {
        if key.len() > 96 || !key.is_ascii() {
            return Err((27, 1));
        }
        g.exact_key(key)
    } else {
        Some(
            value
                .as_u64()
                .and_then(|n| Id::try_from(n).ok())
                .ok_or((27, 1))?,
        )
    };
    Ok(id.and_then(|id| g.nodes.get(&id).map(|node| (id, node.key))))
}

type Triple = (Id, Relation, Id);

pub(in crate::agent::context) struct Edges {
    graph: &'static Graph,
    reverse: bool,
    arcs: Box<[Triple]>,
}

impl Edges {
    const LIMIT: usize = (1 << 18) / size_of::<Triple>();

    pub(in crate::agent::context) fn len(&self) -> usize {
        self.arcs.len()
    }

    pub(in crate::agent::context) fn row(&self, index: usize) -> Option<Value> {
        let &(id, rel, to) = self.arcs.get(index)?;
        Some(if self.reverse {
            json!([id, format!("-{}", rel.key()), to, self.graph.nodes[&to].key])
        } else {
            self.graph.edge(id, rel, to)
        })
    }
}

impl Graph {
    fn edges(&'static self, start: Id, filter: &str, depth: u64) -> R<Edges> {
        let (reverse, key) = match filter.strip_prefix('-') {
            Some(k) => (true, k),
            None => (false, filter),
        };
        if !(1..=4).contains(&depth)
            || (key != "*" && !Relation::ALL.iter().any(|r| r.key() == key))
        {
            return Err((27, 2));
        }
        let mut seen = BTreeSet::from([start]);
        let mut todo = VecDeque::from([(start, 0)]);
        let mut out = vec![];
        while let Some((id, d)) = todo.pop_front() {
            let n = &self.nodes[&id];
            for &(rel, to) in if reverse { &n.back } else { &n.out } {
                if key != "*" && key != rel.key() {
                    continue;
                }
                if out.len() == Edges::LIMIT {
                    return Err((4, out.len() + 1));
                }
                out.push((id, rel, to));
                if d + 1 < depth && seen.insert(to) {
                    todo.push_back((to, d + 1))
                }
            }
        }
        Ok(Edges {
            graph: self,
            reverse,
            arcs: out.into_boxed_slice(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_drift() {
        let make = || Graph::build().unwrap();
        let mut g = make();
        assert!(g.add(1, "other", Rule, "").is_err());
        assert!(g.add(999, "comments", Rule, "").is_err());
        assert!(g.link("compile", Requires, "missing").is_err());
        for (name, edge) in [
            ("comments", Because),
            ("lossy_money", Alternative),
            ("os", Requires),
            ("quote_buy", Because),
        ] {
            let mut g = make();
            let id = g.id(name).unwrap();
            g.nodes
                .get_mut(&id)
                .unwrap()
                .out
                .retain(|&(r, _)| r != edge);
            assert!(g.seal().is_err());
        }
        for name in ["comments", "os", "signed_append"] {
            let mut g = make();
            g.link("compile", Offers, name).unwrap();
            assert!(g.seal().is_err());
        }
        let mut dangling = make();
        dangling.nodes.remove(&4);
        assert!(dangling.seal().is_err());
        g.add(999, "orphan", Rule, "").unwrap();
        assert!(g.seal().is_err());
    }

    #[test]
    fn compact_walk_matches_level_order_and_keeps_the_storage_bound() {
        let g = Graph::get().unwrap();
        for (name, reverse) in [("zyme", false), ("bounded_context", true)] {
            let start = g.id(name).unwrap();
            let view = g.edges(start, if reverse { "-*" } else { "*" }, 4).unwrap();
            assert!(size_of_val(&*view.arcs) <= 1 << 18);
            let mut seen = BTreeSet::from([start]);
            let mut layer = vec![start];
            let mut i = 0;
            for _ in 0..4 {
                let mut next = Vec::new();
                for id in layer {
                    let n = &g.nodes[&id];
                    for &(rel, to) in if reverse { &n.back } else { &n.out } {
                        let label = if reverse {
                            format!("-{}", rel.key())
                        } else {
                            rel.key().to_owned()
                        };
                        assert_eq!(view.row(i), Some(json!([id, label, to, g.nodes[&to].key])));
                        if seen.insert(to) {
                            next.push(to)
                        }
                        i += 1;
                    }
                }
                layer = next;
            }
            assert_eq!(view.len(), i);
            assert_eq!(view.row(i), None);
        }
    }
}
