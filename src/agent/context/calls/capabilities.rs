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
    certified: bool,
    program: bool,
    trainable: bool,
}

impl Scope {
    pub(super) fn new(agent: &Agent, ctx: &super::Context) -> Self {
        let mut scope = Self {
            managed: agent.work.is_some(),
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
            Managed if !a.managed => "needs_17",
            Certified if !a.certified => "needs_14_or_15",
            Call | Managed | Certified | Wire(_) | Op | Event | Type => "available",
            Bridge(_, _) => "needs_bridge",
            Identity | Rule | Check | Contract | Consumer | Metric => "defined",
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

impl Graph {
    pub(super) fn add(
        &mut self,
        id: Id,
        key: &'static str,
        kind: Kind,
        tags: &'static str,
    ) -> R<()> {
        if id == 0 || key.is_empty() || self.nodes.contains_key(&id) || self.names.contains_key(key)
        {
            return Err((27, id as usize));
        }
        self.names.insert(key, id);
        self.nodes.insert(
            id,
            Node {
                key,
                tags,
                kind,
                out: vec![],
                back: vec![],
            },
        );
        Ok(())
    }

    fn id(&self, key: &str) -> R<Id> {
        self.names.get(key).copied().ok_or((36, 0))
    }

    pub(super) fn tags(&mut self, key: &str, tags: &'static str) -> R<()> {
        let id = self.id(key)?;
        self.nodes.get_mut(&id).unwrap().tags = tags;
        Ok(())
    }

    pub(super) fn link(&mut self, src: &str, rel: Relation, dst: &str) -> R<()> {
        let (a, b) = (self.id(src)?, self.id(dst)?);
        if a == b || self.nodes[&a].out.contains(&(rel, b)) {
            return Err((27, a as usize));
        }
        self.nodes.get_mut(&a).unwrap().out.push((rel, b));
        self.nodes.get_mut(&b).unwrap().back.push((rel, a));
        Ok(())
    }

    fn build() -> R<Self> {
        let mut g = Self::default();
        for (base, names, kind) in [
            (100, FLOW.as_slice(), Call),
            (150, JOBS.as_slice(), Call),
            (170, HOST.as_slice(), Managed),
            (300, EVENTS.as_slice(), Event),
        ] {
            for (i, &key) in names.iter().enumerate() {
                g.add(base + i as Id, key, kind, "")?;
            }
        }
        let types = ["root", "u64", "utf8", "bytes", "bool"];
        for (i, key) in types.into_iter().enumerate() {
            g.add(
                400 + i as Id,
                key,
                Type,
                [
                    "sink",
                    "integer amount",
                    "symbol account",
                    "code",
                    "bit boolean",
                ][i],
            )?;
        }
        policy::attach(&mut g)?;
        super::impact::attach(&mut g)?;
        for key in FLOW.iter().chain(&JOBS).chain(&HOST) {
            g.link("zyme", Offers, key)?;
            if super::needs_program(key) {
                g.link(
                    key,
                    Requires,
                    if *key == "improve" {
                        "training_data"
                    } else {
                        "retained_program"
                    },
                )?;
            }
        }
        for key in JOBS {
            g.link("catalog", Offers, key)?
        }
        for key in EVENTS {
            g.link("events", Offers, key)?
        }
        for (key, rel) in g
            .nodes
            .values()
            .filter_map(|n| match n.kind {
                Excluded => Some((n.key, Excludes)),
                External => Some((n.key, Delegates)),
                _ => None,
            })
            .collect::<Vec<_>>()
        {
            g.link("zyme", rel, key)?
        }
        for op in 0..=u8::MAX {
            let Some((input, out)) = ports(op) else {
                continue;
            };
            let key = match op {
                1 => "const",
                2 => "symbol",
                3 => "code",
                10 => "arg",
                16 => "read_balance",
                17 => "read_offers",
                18 => "phase_totals",
                32..=46 => OPS[usize::from(op - 32)],
                48 => "emit",
                49 => "branch",
                50 => "emit_compile",
                51 => "literal_prefix",
                52 => "tune",
                53 => "emit_program",
                54 => "emit_bool",
                64 => "intent_deposit",
                65 => "intent_offer",
                66 => "intent_goal",
                _ => return Err((27, op as usize)),
            };
            g.add(200 + Id::from(op), key, Op, "")?;
            g.link(
                if matches!(op, 32..=46) {
                    "operators"
                } else {
                    "link"
                },
                Offers,
                key,
            )?;
            let mut seen = 0u8;
            for ty in input {
                if seen & (1 << ty) == 0 {
                    g.link(key, Input, types[ty as usize])?;
                    seen |= 1 << ty;
                }
            }
            g.link(key, Output, types[out as usize])?;
            if matches!(op, 16..=18 | 64..=66) {
                g.link(key, Requires, "host_authority")?
            }
        }
        g.seal()?;
        Ok(g)
    }

    fn seal(&self) -> R<()> {
        let root = self.id("zyme")?;
        let mut visited = BTreeSet::from([root]);
        let mut todo = vec![root];
        while let Some(id) = todo.pop() {
            let n = &self.nodes[&id];
            if !n.key.bytes().all(|b| b.is_ascii_graphic())
                || !n.tags.bytes().all(|b| b.is_ascii_graphic() || b == 32)
            {
                return Err((27, id.into()));
            }
            let has = |r| n.out.iter().any(|&(rel, _)| rel == r);
            let parent = |r| n.back.contains(&(r, root));
            let checked = n.out.iter().any(|&(rel, to)| {
                rel == Because
                    && self
                        .nodes
                        .get(&to)
                        .is_some_and(|node| node.out.iter().any(|&(edge, _)| edge == CheckedBy))
            });
            if !match n.kind {
                Excluded => parent(Excludes) && checked && has(Alternative),
                External => parent(Delegates) && checked,
                Goal => parent(Targets) && has(Because) && has(Requires),
                Check => n.back.iter().any(|&(rel, _)| rel == CheckedBy),
                Contract | Metric => {
                    has(CheckedBy) && n.back.iter().any(|&(rel, _)| rel == MeasuredBy)
                }
                Op => has(Output),
                _ => true,
            } {
                return Err((27, id.into()));
            }
            for &(rel, to) in &n.out {
                let dst = self.nodes.get(&to).ok_or((36, to.into()))?;
                if !dst.back.contains(&(rel, id))
                    || !match rel {
                        CheckedBy => dst.kind == Check,
                        ConsumedBy => dst.kind == Consumer,
                        ComparedAt => n.kind == Contract && dst.kind == Consumer,
                        MeasuredBy => {
                            matches!(dst.kind, Contract | Metric)
                                && matches!(
                                    n.kind,
                                    Call | Wire(_)
                                        | Bridge(_, _)
                                        | Op
                                        | Event
                                        | Managed
                                        | Certified
                                )
                        }
                        Input | Output => n.kind == Op && dst.kind == Type,
                        Excludes => dst.kind == Excluded,
                        Delegates => dst.kind == External,
                        Targets => dst.kind == Goal,
                        Prioritizes | Because => matches!(dst.kind, Rule | Identity),
                        Offers | Uses | Requires | Prefers | Fallback => {
                            !matches!(dst.kind, Excluded | Goal | External | Check)
                        }
                        Alternative => !matches!(dst.kind, Excluded | Goal | Check),
                    }
                {
                    return Err((27, id.into()));
                }
                if visited.insert(to) {
                    todo.push(to)
                }
            }
        }
        if let Some(&id) = self.nodes.keys().find(|id| !visited.contains(id)) {
            return Err((36, id.into()));
        }
        Ok(())
    }

    fn get() -> R<&'static Self> {
        static GRAPH: OnceLock<R<Graph>> = OnceLock::new();
        GRAPH.get_or_init(Self::build).as_ref().map_err(|e| *e)
    }
}

pub(super) fn exact(value: &Value) -> R<Option<(Id, &'static str)>> {
    let g = Graph::get()?;
    let id = if let Some(key) = value.as_str() {
        if key.len() > 96 || !key.is_ascii() {
            return Err((27, 1));
        }
        g.names.get(key).copied()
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
