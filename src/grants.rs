use std::collections::{BTreeMap, BTreeSet};

mod wire;
pub(crate) use wire::{STEPS, describe, preview, retained, run, templates};

pub const LIMIT: usize = 256;
pub const READ: u32 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Stamp {
    pub market: u64,
    pub session: u64,
    pub actor: u64,
    pub revision: u64,
}

impl Stamp {
    fn known(self) -> bool {
        self.market != 0 && self.session != 0 && self.revision != 0
    }
    fn same_reader(self, other: Self) -> bool {
        self.market == other.market && self.session == other.session && self.actor == other.actor
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Order {
    pub id: u64,
    pub need: u64,
    pub payer: u64,
    pub maker: u64,
    pub body_key: u64,
    pub disputed: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct ResolvedInput {
    pub input: u64,
    pub consumer: u64,
    pub need: u64,
    pub payer: u64,
    pub named: u64,
    pub resolved: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Path {
    Anonymous,
    Party,
    Missing,
    Need,
    Payer,
    Maker,
    Source,
    Named(u64),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    Changed,
    Party,
    Both,
    Revoked,
    Future,
    Neither,
}

pub struct Page<'a> {
    pub at: Stamp,
    pub inputs: &'a [ResolvedInput],
}

fn path(actor: u64, order: Order, input: Option<ResolvedInput>) -> Path {
    if actor == 0 {
        return Path::Anonymous;
    }
    if actor == order.payer || actor == order.maker {
        return Path::Party;
    }
    let Some(edge) = input else {
        return Path::Missing;
    };
    if order.need == 0 || edge.need != order.need {
        Path::Need
    } else if order.payer != edge.payer {
        Path::Payer
    } else if actor != edge.named {
        Path::Maker
    } else if edge.resolved != order.id || edge.consumer == 0 || edge.consumer == order.id {
        Path::Source
    } else {
        Path::Named(edge.consumer)
    }
}

fn index(page: Page<'_>) -> Option<BTreeMap<u64, ResolvedInput>> {
    if !page.at.known() || page.inputs.len() > LIMIT {
        return None;
    }
    let mut index = BTreeMap::new();
    for &edge in page.inputs {
        if edge.input == 0 || index.insert(edge.input, edge).is_some() {
            return None;
        }
    }
    Some(index)
}

pub struct Plan<'a> {
    pin: Stamp,
    orders: &'a [Order],
    paths: BTreeMap<u64, Path>,
}

pub struct View {
    pub order: u64,
    pub state: State,
    pub literal: Option<usize>,
    pub review: bool,
    pub allowed: u32,
    pub denied: u32,
}

pub struct Reply {
    pub same_reader: bool,
    pub fresh: bool,
    pub slots: Vec<View>,
}

impl<'a> Plan<'a> {
    pub fn prepare(pin: Page<'_>, orders: &'a [Order]) -> Option<Self> {
        if orders.is_empty() || orders.len() > LIMIT {
            return None;
        }
        let at = pin.at;
        let inputs = index(pin)?;
        let mut seen = BTreeMap::new();
        let mut paths = BTreeMap::new();
        for &o in orders {
            if o.id == 0
                || o.payer == 0
                || o.maker == 0
                || o.body_key == 0
                || seen.insert(o.id, o).is_some_and(|first| first != o)
            {
                return None;
            }
            paths
                .entry(o.id)
                .or_insert_with(|| path(at.actor, o, inputs.get(&o.id).copied()));
        }
        if !inputs.keys().all(|id| paths.contains_key(id)) {
            return None;
        }
        Some(Self {
            pin: at,
            orders,
            paths,
        })
    }

    pub fn paths(&self) -> impl Iterator<Item = (u64, Path)> + '_ {
        self.paths.iter().map(|(&id, &p)| (id, p))
    }

    pub fn recheck(&self) -> impl Iterator<Item = u64> + '_ {
        self.paths()
            .filter_map(|(id, p)| matches!(p, Path::Named(_)).then_some(id))
    }

    pub fn seal(
        self,
        checked: Page<'_>,
        now: Stamp,
        visible: &[u64],
        requested: u32,
    ) -> Option<Reply> {
        let at = checked.at;
        let inputs = index(checked)?;
        let same_reader = self.pin.same_reader(at) && self.pin.same_reader(now);
        let fresh = same_reader && now.known() && now == at && at.revision >= self.pin.revision;
        if visible.len() > self.paths.len() || !inputs.keys().all(|id| self.paths.contains_key(id))
        {
            return None;
        }
        let mut witness = BTreeSet::new();
        for &id in visible {
            if !self.paths.contains_key(&id) || !witness.insert(id) {
                return None;
            }
        }
        let mut first = BTreeMap::new();
        let mut slots = Vec::with_capacity(self.orders.len());
        for (i, &o) in self.orders.iter().enumerate() {
            let prior = self.paths[&o.id];
            let live = path(at.actor, o, inputs.get(&o.id).copied());
            let state = if !fresh {
                State::Changed
            } else if prior == Path::Party {
                State::Party
            } else {
                match (
                    matches!(prior, Path::Named(_)),
                    matches!(live, Path::Named(_)),
                ) {
                    (true, true) => State::Both,
                    (true, false) => State::Revoked,
                    (false, true) => State::Future,
                    (false, false) => State::Neither,
                }
            };
            let allowed = if matches!(state, State::Party | State::Both) && witness.contains(&o.id)
            {
                requested & READ
            } else {
                0
            };
            let literal = (allowed != 0).then(|| *first.entry(o.body_key).or_insert(i));
            slots.push(View {
                order: o.id,
                state,
                literal,
                review: o.disputed && literal.is_some(),
                allowed,
                denied: requested & !allowed,
            });
        }
        Some(Reply {
            same_reader,
            fresh,
            slots,
        })
    }
}
