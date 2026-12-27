use crate::{
    R, Value, json,
    settle::{counted, id, list, num, packed, token, tuple},
    tranche::Step,
};
use std::collections::{BTreeMap, BTreeSet};
mod owners;

#[rustfmt::skip]
pub(crate) const STEPS: &[Step] = &[
    Step { id:1020, key:"payer_filter.fund_page_chain", name:"payer_chain", fields:&["pin:[fund,rev]","pages:[fund,rev,cursor,rows,next0]*"], tags:"payer_chain fund strict cursor pinned page chain", out:"rows:[id,payer?,funding01,earned,free]* next terminal", after:None },
    Step { id:1021, key:"payer_filter.offer_reconciliation", name:"payer_reconcile", fields:&["pin:[fund,rev]","pages:[fund,rev,cursor,rows,next0]*","expected_ids"], tags:"payer_reconcile canonical ordered offer conflict", out:"offers or refetch cursor", after:Some(1020) },
    Step { id:1022, key:"payer_filter.active_owner_index", name:"payer_index", fields:&["rows:[id,payer?,phase,earned,free]*"], tags:"payer_index funding cancelled paid ignored phase owner index", out:"owners:[payer?,active]* active counted", after:Some(1021) },
    Step { id:1023, key:"payer_filter.departure_classification", name:"payer_role", fields:&["actor?","rows:[id,payer?,phase,earned,free]*"], tags:"payer_role membership departure rejoin", out:"[active|left|absent|unknown,active,counted]", after:Some(1022) },
    Step { id:1024, key:"payer_filter.late_owner_witness", name:"payer_witness", fields:&["actor?","pin:[fund,rev]","pages:[fund,rev,cursor,rows,next0]*"], tags:"payer_witness late first active offer witness", out:"[role,[id,page,index]?]", after:Some(1020) },
    Step { id:1025, key:"payer_filter.membership_delta_update", name:"payer_delta", fields:&["pin:[fund,rev]","rows:[id,payer?,phase,earned,free]*","through_revision","deltas:[fund,rev,[id,payer?,old01?,phase,earned,free]*]*"], tags:"payer_delta adjacent revision phase change counts", out:"owners active counted revision or rescan", after:Some(1022) },
    Step { id:1026, key:"payer_filter.compact_owner_projection", name:"payer_pack", fields:&["pin:[fund,rev]","owners:[payer?,active]*","next0"], tags:"payer_pack compact repeated long owners 65536 bytes", out:"[pin,next0,owners] or hold", after:Some(1022) },
    Step { id:1027, key:"payer_filter.batched_membership_lookup", name:"payer_batch", fields:&["actors","pin:[fund,rev]","packed:[pin,next0,owners]"], tags:"payer_batch membership lookup repeated veto partial", out:"roles in actor order", after:Some(1026) },
    Step { id:1028, key:"payer_filter.incomplete_scan_disposition", name:"payer_budget", fields:&["actor?","pin:[fund,rev]","pages:[fund,rev,cursor,rows,next0]*","max_calls:1..2"], tags:"payer_budget incomplete fund scan limit two calls", out:"[veto|clear|defer|next,cursor?]", after:Some(1024) },
    Step { id:1029, key:"payer_filter.payer_evidence_projection", name:"payer_evidence", fields:&["actor?","pin:[fund,rev]","pages:[fund,rev,cursor,rows,next0]*"], tags:"payer_evidence active veto left absence proof", out:"role active counted witness or terminal proof", after:Some(1023) },
];

const MAX: usize = 1024;
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Party {
    Id(u64),
    Name(String),
}
impl serde::Serialize for Party {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Id(n) => s.serialize_u64(*n),
            Self::Name(text) => s.serialize_str(text),
        }
    }
}
fn party(v: &Value) -> Option<Option<Party>> {
    Some(match v {
        Value::Null => None,
        Value::String(_) => Some(Party::Name(token(v, 100)?.to_owned())),
        _ => Some(Party::Id(id(v)?)),
    })
}
pub(crate) fn pin(v: &Value) -> Option<[u64; 2]> {
    let [fund, revision] = tuple(v)?;
    Some([id(fund)?, id(revision)?])
}
fn phase(v: &Value) -> Option<bool> {
    match v.as_str() {
        Some("funding") => Some(true),
        Some("cancelled" | "paid" | "ignored" | "offered" | "expired") => Some(false),
        _ => crate::settle::bit(v),
    }
}
struct Offer {
    key: u64,
    payer: Option<Party>,
    live: bool,
    earned: u64,
    free: u64,
}
impl Offer {
    fn from_fields(fields: [&Value; 5]) -> Option<Self> {
        let [key, owner, state, e, f] = fields;
        let (live, earned, free) = (phase(state)?, num(e)?, num(f)?);
        if (live && earned < 2) || earned.checked_add(free)? > 1_000_000_000 {
            return None;
        }
        Some(Self {
            key: id(key)?,
            payer: party(owner)?,
            live,
            earned,
            free,
        })
    }
    fn load(v: &Value) -> Option<Self> {
        let [key, owner, state, e, f] = tuple(v)?;
        Self::from_fields([key, owner, state, e, f])
    }
    fn row(&self) -> Value {
        json!([
            self.key,
            self.payer,
            u8::from(self.live),
            self.earned,
            self.free
        ])
    }
}

type Offers = BTreeMap<u64, Offer>;
fn offers(v: &Value) -> Option<Offers> {
    let mut rows = Offers::new();
    for item in list(v, 1, MAX)? {
        let row = Offer::load(item)?;
        if rows.last_key_value().is_some_and(|(&k, _)| k >= row.key) {
            return None;
        }
        rows.insert(row.key, row);
    }
    Some(rows)
}

#[derive(Default)]
pub(crate) struct Index {
    owners: BTreeMap<Option<Party>, u64>,
    pub(crate) active: u64,
    pub(crate) total: u64,
}
impl Index {
    fn load(rows: &Offers) -> Option<Self> {
        let mut result = Self::default();
        for row in rows.values() {
            let n = result.owners.entry(row.payer.clone()).or_default();
            if row.live {
                *n = n.checked_add(1)?;
                result.active = result.active.checked_add(1)?;
                result.total = result.total.checked_add(counted(row.earned)?)?;
            }
        }
        Some(result)
    }
    fn data(&self) -> Value {
        json!({"owners":self.owners.iter().collect::<Vec<_>>(),"active":self.active,"counted":self.total})
    }
    fn role(&self, actor: &Option<Party>, complete: bool) -> &'static str {
        if actor.is_none() {
            return "unknown";
        }
        let mine = self.owners.get(actor);
        if mine.is_some_and(|n| *n > 0) {
            "active"
        } else if !complete
            || self.owners.get(&None).is_some_and(|n| *n > 0)
            || self.owners.keys().any(|owner| {
                matches!(
                    (actor, owner),
                    (Some(Party::Id(_)), Some(Party::Name(_)))
                        | (Some(Party::Name(_)), Some(Party::Id(_)))
                )
            })
        {
            "unknown"
        } else if mine.is_some() {
            "left"
        } else if self.owners.contains_key(&None) {
            "unknown"
        } else {
            "absent"
        }
    }
    pub(crate) fn maker(&self, maker: u64) -> &'static str {
        self.role(&Some(Party::Id(maker)), true)
    }
}

pub(crate) fn live_total(v: &Value) -> Option<u64> {
    Some(Index::load(&offers(v)?)?.total)
}

pub(crate) struct Scan {
    rows: Offers,
    positions: BTreeMap<u64, [u64; 3]>,
    pub(crate) next: u64,
    pub(crate) index: Index,
}
fn inspect(scope: [u64; 2], pages: &Value) -> Option<Result<Scan, u64>> {
    let (mut rows, mut positions) = (Offers::new(), BTreeMap::new());
    let (mut next, mut last) = (0, 0);
    for (page, raw) in list(pages, 1, 16)?.iter().enumerate() {
        let [fund, rev, cursor, items, after] = tuple(raw)?;
        if [id(fund)?, id(rev)?] != scope || num(cursor)? != next || page > 0 && next == 0 {
            return Some(Err(next));
        }
        for (i, v) in list(items, 1, 64)?.iter().enumerate() {
            let row = Offer::load(v)?;
            if row.key <= last || page > 0 && i == 0 && row.key != next {
                return Some(Err(row.key.min(next)));
            }
            last = row.key;
            positions.insert(last, [last, page as u64, i as u64]);
            rows.insert(last, row);
        }
        next = num(after)?;
        if next != 0 && next <= last {
            return Some(Err(next));
        }
    }
    let index = Index::load(&rows)?;
    Some(Ok(Scan {
        rows,
        positions,
        next,
        index,
    }))
}

pub(crate) fn scan(scope: [u64; 2], pages: &Value) -> Option<Scan> {
    inspect(scope, pages)?.ok()
}
impl Scan {
    fn stream(&self) -> Value {
        json!({"rows":self.rows.values().map(Offer::row).collect::<Vec<_>>(),"next":self.next,"terminal":self.next==0})
    }
    fn witness(&self, actor: &Option<Party>) -> Option<[u64; 3]> {
        self.rows
            .values()
            .find(|v| v.live && actor.is_some() && v.payer == *actor)
            .and_then(|v| self.positions.get(&v.key).copied())
    }
}

fn reconcile(scope: &Value, pages: &Value, ids: &Value) -> Option<Value> {
    let mut prev = 0;
    let mut expected = vec![];
    for key in list(ids, 1, MAX)? {
        let k = id(key)?;
        if k <= prev {
            return None;
        }
        expected.push(k);
        prev = k;
    }
    let found = match inspect(pin(scope)?, pages)? {
        Ok(found) => found,
        Err(cursor) => return Some(json!({"refetch":cursor})),
    };
    let mut keys = found.rows.keys().copied();
    for want in expected {
        match keys.next() {
            Some(actual) if actual == want => (),
            Some(actual) => return Some(json!({"refetch":actual.min(want)})),
            None => {
                return Some(json!({"refetch":if found.next==0{want}else{want.min(found.next)}}));
            }
        }
    }
    if let Some(extra) = keys.next() {
        return Some(json!({"refetch":extra}));
    }
    if found.next != 0 {
        return Some(json!({"refetch":found.next}));
    }
    Some(json!({"offers":found.rows.values().map(Offer::row).collect::<Vec<_>>()}))
}

fn preview(name: &str, args: &[&Value]) -> Option<Value> {
    match (name, args) {
        ("payer_chain", [scope, pages]) => Some(scan(pin(scope)?, pages)?.stream()),
        ("payer_reconcile", [scope, pages, ids]) => reconcile(scope, pages, ids),
        ("payer_index", [rows]) => Some(Index::load(&offers(rows)?)?.data()),
        ("payer_role", [actor, rows]) => {
            let index = Index::load(&offers(rows)?)?;
            Some(json!([
                index.role(&party(actor)?, true),
                index.active,
                index.total
            ]))
        }
        ("payer_delta", [scope, rows, through, changes]) => {
            owners::delta(pin(scope)?, offers(rows)?, id(through)?, changes)
        }
        ("payer_pack", [scope, items, next]) => owners::pack(scope, items, next),
        ("payer_batch", [actors, scope, payload]) => owners::batch(actors, scope, payload),
        ("payer_budget", [actor, scope, pages, limit]) => {
            owners::budget(party(actor)?, pin(scope)?, pages, limit)
        }
        ("payer_witness" | "payer_evidence", [actor, scope, pages]) => {
            let who = party(actor)?;
            let found = scan(pin(scope)?, pages)?;
            let role = found.index.role(&who, found.next == 0);
            let witness = found.witness(&who);
            if name == "payer_witness" {
                return Some(json!([role, witness]));
            }
            let proof = if matches!(role, "absent" | "left") {
                Some(crate::library::hash(&json!([scope, actor, pages])))
            } else {
                None
            };
            Some(json!({"role":role,"witness":witness,"terminal_proof":proof,
                "active":found.index.active,"counted":found.index.total,"next":found.next}))
        }
        _ => None,
    }
}

pub(crate) fn run(name: &str, params: &[&Value]) -> R<Value> {
    preview(name, params).ok_or((27, 0))
}
