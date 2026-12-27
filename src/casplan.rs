use crate::coalesce::wire::{Key, bounded, id, key, keys, row, rows, same_scope};
use crate::{R, Value, json, tranche::Step};
use std::collections::{BTreeMap, BTreeSet};

mod bundle;
mod race;

const IMAGE: &str = "image:[[scope,key],rev,value]";
const STATE: &str = "images:[[scope,key],rev,value]*";
const EDITS: &str = "edits:[intent,writer,[scope,key],base,value]*";

#[rustfmt::skip]
pub(crate) const STEPS: &[Step] = &[
    Step {
        id: 1080, key: "revision_cas.contender_manifest", name: "cas_manifest",
        fields: &[EDITS],
        tags: "cas_manifest barrier key base revision original edit writer",
        out: "[[scope,key],base,[[intent,writer]]]*", after: None,
    },
    Step {
        id: 1081, key: "revision_cas.conditional_create", name: "cas_create",
        fields: &["target:[scope,key]", "existing:[target,owner,value]|null", "offers:[intent,owner,value]*"],
        tags: "cas_create conditional create owner absent equal proposals",
        out: "[stored,[intent,created,owner]*]", after: None,
    },
    Step {
        id: 1082, key: "revision_cas.guarded_edit", name: "cas_edit",
        fields: &[IMAGE, EDITS],
        tags: "cas_edit guarded compare publish revision append winner",
        out: "[image,[intent,commit|stale,revision]*,append_ids]", after: Some(1080),
    },
    Step {
        id: 1083, key: "revision_cas.refresh_decision", name: "cas_refresh",
        fields: &[IMAGE, "history:[target,rev,value]*"],
        tags: "cas_refresh ABA base payload revision recheck history",
        out: "[reusable,current_revision]", after: Some(1082),
    },
    Step {
        id: 1084, key: "revision_cas.atomic_edit_bundle", name: "cas_bundle",
        fields: &[STATE, "bundles:[intent,writer,[[target,base,value]]]*"],
        tags: "cas_bundle atomic overlapping guarded patches publish bundle",
        out: "[images,[intent,committed,[target,current]|null]*]", after: Some(1082),
    },
    Step {
        id: 1085, key: "revision_cas.independent_edit_split", name: "cas_split",
        fields: &["sets:[intent,read_keys,write_keys]* keys:[scope,key][]"],
        tags: "cas_split independent conflict components read write sets stripe",
        out: "[parallel_ids,conflict_groups]", after: Some(1080),
    },
    Step {
        id: 1086, key: "revision_cas.intent_deduplication", name: "cas_once",
        fields: &[IMAGE, EDITS],
        tags: "cas_once intent idempotent duplicate conflict collision receipt",
        out: "[image,[intent,commit|stale|conflict,revision|null]*,append_ids]", after: Some(1082),
    },
    Step {
        id: 1087, key: "revision_cas.reservation_withdrawal", name: "cas_withdraw",
        fields: &[IMAGE, "events:[reserve,lease,owner,patch]|[cancel|publish,lease,owner]*"],
        tags: "cas_withdraw reservation withdraw cancel transfer late publish owner",
        out: "[image,published_owner|null,[lease,state]*]", after: Some(1082),
    },
    Step {
        id: 1088, key: "revision_cas.conflict_excerpt", name: "cas_excerpt",
        fields: &[STATE, "guards:[[scope,key],base,value]*"],
        tags: "cas_excerpt failed guarded bundle conflict minimal pinned reread",
        out: "[[target,expected,actual]*,reread_keys]", after: Some(1084),
    },
    Step {
        id: 1089, key: "revision_cas.race_reproducer", name: "cas_replay",
        fields: &[IMAGE, "seed", "writers:2..64", "trace:[compare|publish,writer]*", "reported:[writer,committed,rev]"],
        tags: "cas_replay seeded stale compare publish wrong winner minimal replay",
        out: "[seed,expected,reduced_trace,[[base,tip,writers,conflicts],winners,appends]]", after: Some(1082),
    },
];

pub(crate) fn run(name: &str, params: &[&Value]) -> R<Value> {
    match (name, params) {
        ("cas_manifest", [edits]) => manifest(edits),
        ("cas_create", [target, existing, offers]) => create(target, existing, offers),
        ("cas_edit", [image, edits]) => apply(image, edits, false),
        ("cas_refresh", [image, history]) => refresh(image, history),
        ("cas_bundle", [state, bundles]) => bundle::atomic(state, bundles),
        ("cas_split", [sets]) => bundle::split(sets),
        ("cas_once", [image, calls]) => apply(image, calls, true),
        ("cas_withdraw", [image, events]) => race::reservation(image, events),
        ("cas_excerpt", [state, guards]) => bundle::excerpt(state, guards),
        ("cas_replay", [image, seed, writers, trace, reported]) => {
            race::replay(image, seed, writers, trace, reported)
        }
        _ => None,
    }
    .ok_or((27, 0))
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Cell {
    key: Key,
    rev: u64,
    value: u64,
}

impl Cell {
    fn parse(v: &Value) -> Option<Self> {
        let [target, rev, value] = row(v)?;
        Self::new(target, rev, value)
    }

    fn new(target: &Value, rev: &Value, value: &Value) -> Option<Self> {
        Some(Self {
            key: key(target)?,
            rev: rev.as_u64()?,
            value: value.as_u64()?,
        })
    }

    fn image(self) -> Value {
        json!([self.key, self.rev, self.value])
    }

    fn update(&mut self, patch: Self) -> Option<bool> {
        if self.key != patch.key {
            return None;
        }
        if self.rev != patch.rev {
            return Some(false);
        }
        self.rev = self.rev.checked_add(1)?;
        self.value = patch.value;
        Some(true)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Edit {
    intent: u64,
    writer: u64,
    patch: Cell,
}

fn edits(v: &Value, replays: bool) -> Option<Vec<Edit>> {
    let mut seen = BTreeSet::new();
    rows(v, 1, 64)?
        .iter()
        .map(|r| {
            let [intent, writer, target, base, value] = row(r)?;
            let intent = id(intent)?;
            if !replays && !seen.insert(intent) {
                return None;
            }
            Some(Edit {
                intent,
                writer: id(writer)?,
                patch: Cell::new(target, base, value)?,
            })
        })
        .collect()
}

fn manifest(v: &Value) -> Option<Value> {
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for edit in edits(v, false)? {
        groups
            .entry((edit.patch.key, edit.patch.rev))
            .or_default()
            .push([edit.intent, edit.writer]);
    }
    Some(Value::Array(
        groups
            .into_iter()
            .map(|((key, base), ids)| json!([key, base, ids]))
            .collect(),
    ))
}

fn create(target: &Value, existing: &Value, offers: &Value) -> Option<Value> {
    let target = key(target)?;
    let mut stored = if existing.is_null() {
        None
    } else {
        let [k, owner, value] = row(existing)?;
        if key(k)? != target {
            return None;
        }
        Some((target, id(owner)?, value.as_u64()?))
    };
    let mut seen = BTreeSet::new();
    let mut replies = vec![];
    for offer in rows(offers, 1, 64)? {
        let [intent, owner, value] = row(offer)?;
        let intent = id(intent)?;
        if !seen.insert(intent) {
            return None;
        }
        let created = stored.is_none();
        let stored = stored.get_or_insert((target, id(owner)?, value.as_u64()?));
        replies.push((intent, created, stored.1));
    }
    Some(json!([stored, replies]))
}

fn apply(image: &Value, v: &Value, replays: bool) -> Option<Value> {
    let mut cell = Cell::parse(image)?;
    let mut receipts = BTreeMap::<u64, (Edit, Value)>::new();
    let mut replies = vec![];
    let mut appends = vec![];
    for edit in edits(v, replays)? {
        let id = edit.intent;
        if let Some((prior, receipt)) = receipts.get(&id) {
            replies.push(if *prior == edit {
                receipt.clone()
            } else {
                json!([id, "conflict", null])
            });
            continue;
        }
        let status = if cell.update(edit.patch)? {
            appends.push(id);
            "commit"
        } else {
            "stale"
        };
        let receipt = json!([id, status, cell.rev]);
        receipts.insert(id, (edit, receipt.clone()));
        replies.push(receipt);
    }
    Some(json!([cell.image(), replies, appends]))
}

fn refresh(image: &Value, history: &Value) -> Option<Value> {
    let saved = Cell::parse(image)?;
    let mut last = None::<u64>;
    for v in rows(history, 1, 64)? {
        let cell = Cell::parse(v)?;
        if cell.key != saved.key
            || (cell.rev == saved.rev && cell.value != saved.value)
            || last.is_some_and(|n| n.checked_add(1) != Some(cell.rev))
        {
            return None;
        }
        last = Some(cell.rev);
    }
    let tip = last?;
    (saved.rev <= tip).then(|| json!([tip == saved.rev, tip]))
}
