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
}
