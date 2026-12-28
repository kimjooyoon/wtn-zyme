use crate::findex::graph::{self, Graph};
use crate::findex::{Id, id, ids, imports, list, mask, page, pins, row, text};
use crate::{R, Value, json, tranche::Step};
use std::collections::{BTreeMap, BTreeSet};

mod impact;
mod patch;

const ORIGINS: &str = "before:[id,origin,qualified_symbol]*";
const SCHEMA: &str = "before:[field,uint_bits,required_bool,default|null]*";
const BEFORE: &str = "before:[nodes:[id,ir,mask]*,edges:[src,alias|call,dst]*]";
const AFTER: &str = "after:graph";
const EDIT: &str = "edit:[[[id,old|null,new|null]...],[[src,kind,dst,add_bool]...]]";

#[rustfmt::skip]
pub(crate) const STEPS: &[Step] = &[
    Step {
        id: 920, key: "feature_delta.rename_witness", name: "fd_rename",
        fields: &[ORIGINS,"after:origins"],
        tags: "fd_rename persistent id declaration identity relocation module",
        out: "{moves:[id,from,to]*,added,removed}", after: None,
    },
    Step {
        id: 921, key: "feature_delta.schema_diff", name: "fd_schema",
        fields: &[SCHEMA,"after:schema"],
        tags: "fd_schema wire compatibility numeric width required default",
        out: "[additive|breaking,breaking_fields]", after: None,
    },
    Step {
        id: 922, key: "feature_delta.effect_widen", name: "fd_widen",
        fields: &[BEFORE,AFTER,"roots:ids"],
        tags: "fd_widen authority effect increase indirect write path",
        out: "[root,[[new_bit,path]...]]*", after: Some(921),
    },
    Step {
        id: 923, key: "feature_delta.obligation_cut", name: "fd_cut",
        fields: &[BEFORE,AFTER,"clients:ids"],
        tags: "fd_cut changed edge minimal recheck roots consumers",
        out: "{added,removed,affected,roots}", after: Some(922),
    },
    Step {
        id: 924, key: "feature_delta.retired_key", name: "fd_retired",
        fields: &["live:ids","retired:[id,successor|null]*","query:id"],
        tags: "fd_retired tombstone chain replacement reused number",
        out: "[live|retired|unknown,chain,bound_id|null]", after: Some(920),
    },
    Step {
        id: 925, key: "feature_delta.parallel_edits", name: "fd_parallel",
        fields: &[crate::findex::GRAPH,EDIT,"other:edit"],
        tags: "fd_parallel commutation witness disjoint overlapping patches",
        out: "{commutes,root|null} node=[ir,mask]", after: Some(923),
    },
    Step {
        id: 926, key: "feature_delta.peer_drift", name: "fd_peers",
        fields: &["before:[peer,pin]*","after:locks","imports:[consumer,peer]*"],
        tags: "fd_peers version pin drift transitive importers",
        out: "{changed,affected}", after: None,
    },
    Step {
        id: 927, key: "feature_delta.evidence_delta", name: "fd_evidence",
        fields: &[BEFORE,AFTER,"proofs:[witness,root,obligation,inputs]*","current:[root,obligation,inputs]*"],
        tags: "fd_evidence proof inputs surviving witness obligation change",
        out: "surviving_witness_ids", after: Some(923),
    },
    Step {
        id: 928, key: "feature_delta.delta_resume", name: "fd_resume",
        fields: &["epochs:[from,to]","before:ids","after:ids","take:1..32","cursor|null"],
        tags: "fd_resume coalesced delete insert suffix checkpoint generation",
        out: "{page:[remove|add,id]*,next:cursor|null}", after: Some(924),
    },
    Step {
        id: 929, key: "feature_delta.inverse_update", name: "fd_inverse",
        fields: &[crate::findex::GRAPH,EDIT,"reverse:edit"],
        tags: "fd_inverse restore canonical root undo dependency patch",
        out: "{restored,root|null} node=[ir,mask]", after: Some(925),
    },
];

pub(crate) fn run(name: &str, params: &[&Value]) -> R<Value> {
    match (name, params) {
        ("fd_rename", [a, b]) => rename(a, b),
        ("fd_schema", [a, b]) => schema_diff(a, b),
        ("fd_widen", [a, b, roots]) => impact::widen(a, b, roots),
        ("fd_cut", [a, b, roots]) => impact::cut(a, b, roots),
        ("fd_retired", [live, retired, key]) => retired_key(live, retired, key),
        ("fd_parallel", [g, a, b]) => patch::parallel(g, a, b),
        ("fd_peers", [a, b, links]) => impact::peers(a, b, links),
        ("fd_evidence", [a, b, proofs, goals]) => impact::evidence(a, b, proofs, goals),
        ("fd_resume", [epochs, a, b, n, token]) => resume(epochs, a, b, n, token),
        ("fd_inverse", [g, a, b]) => patch::inverse(g, a, b),
        _ => None,
    }
    .ok_or((27, 0))
}

fn origins(v: &Value) -> Option<BTreeMap<Id, (Id, &str)>> {
    let mut index = BTreeMap::new();
    let mut sources = BTreeSet::new();
    let mut names = BTreeSet::new();
    for item in list(v)? {
        let [key, origin, name] = row(item)?;
        let (key, origin, name) = (id(key)?, id(origin)?, text(name)?);
        if !sources.insert(origin)
            || !names.insert(name)
            || index.insert(key, (origin, name)).is_some()
        {
            return None;
        }
    }
    Some(index)
}

fn rename(a: &Value, b: &Value) -> Option<Value> {
    let (old, new) = (origins(a)?, origins(b)?);
    let before: BTreeSet<_> = old.keys().copied().collect();
    let after: BTreeSet<_> = new.keys().copied().collect();
    let mut moves = Vec::new();
    for key in before.intersection(&after) {
        let (origin, from) = old[key];
        let (next, to) = new[key];
        if origin != next {
            return None;
        }
        if from != to {
            moves.push((*key, from, to));
        }
    }
    Some(json!({"moves":moves,"added":&after-&before,"removed":&before-&after}))
}

struct Field {
    bits: u64,
    required: bool,
    default: Option<u64>,
}

fn schema(v: &Value) -> Option<BTreeMap<Id, Field>> {
    let mut fields = BTreeMap::new();
    for item in list(v)? {
        let [key, bits, required, default] = row(item)?;
        let bits = bits.as_u64()?;
        let required = required.as_bool()?;
        if !matches!(bits, 8 | 16 | 32 | 64) {
            return None;
        }
        let default = if default.is_null() {
            None
        } else {
            let value = default.as_u64()?;
            if required || (bits < 64 && value >= 1_u64 << bits) {
                return None;
            }
            Some(value)
        };
        if fields
            .insert(
                id(key)?,
                Field {
                    bits,
                    required,
                    default,
                },
            )
            .is_some()
        {
            return None;
        }
    }
    Some(fields)
}

fn schema_diff(a: &Value, b: &Value) -> Option<Value> {
    let (old, new) = (schema(a)?, schema(b)?);
    let mut breaking = BTreeSet::new();
    for (key, prior) in &old {
        if new.get(key).is_none_or(|next| {
            next.bits < prior.bits
                || (!prior.required && (next.required || next.default != prior.default))
        }) {
            breaking.insert(*key);
        }
    }
    for (key, field) in &new {
        if field.required && !old.contains_key(key) {
            breaking.insert(*key);
        }
    }
    let status = if breaking.is_empty() {
        "additive"
    } else {
        "breaking"
    };
    Some(json!([status, breaking]))
}

pub(crate) struct Retired {
    live: BTreeSet<Id>,
    links: BTreeMap<Id, Option<Id>>,
}
impl Retired {
    pub(crate) fn parse(live: &Value, retired: &Value) -> Option<Self> {
        let live = ids(live)?;
        let mut links = BTreeMap::new();
        for item in list(retired)? {
            let [from, to] = row(item)?;
            let from = id(from)?;
            let to = if to.is_null() { None } else { Some(id(to)?) };
            if live.contains(&from) || links.insert(from, to).is_some() {
                return None;
            }
        }

        let mut done = BTreeSet::new();
        for &start in links.keys() {
            let mut at = Some(start);
            let mut route = Vec::new();
            while let Some(k) = at {
                if live.contains(&k) || done.contains(&k) {
                    break;
                }
                if route.len() >= links.len() {
                    return None;
                }
                route.push(k);
                at = *links.get(&k)?;
            }
            done.extend(route);
        }
        Some(Self { live, links })
    }
    pub(crate) fn query(&self, query: &Value) -> Option<Value> {
        let key = id(query)?;
        let mut chain = Vec::new();
        if self.links.contains_key(&key) {
            let mut at = Some(key);
            while let Some(k) = at {
                chain.push(k);
                if self.live.contains(&k) {
                    break;
                }
                at = *self.links.get(&k)?;
            }
        }
        if self.live.contains(&key) {
            Some(json!(["live", [key], key]))
        } else if chain.is_empty() {
            Some(json!(["unknown", [], null]))
        } else {
            Some(json!(["retired", chain, null]))
        }
    }
}

fn retired_key(live: &Value, retired: &Value, query: &Value) -> Option<Value> {
    Retired::parse(live, retired)?.query(query)
}

fn resume(epochs: &Value, a: &Value, b: &Value, n: &Value, token: &Value) -> Option<Value> {
    let [from, to] = row(epochs)?;
    if id(from)? >= id(to)? {
        return None;
    }
    let (old, new) = (ids(a)?, ids(b)?);
    let stream: Vec<_> = old
        .difference(&new)
        .map(|key| json!(["remove", key]))
        .chain(new.difference(&old).map(|key| json!(["add", key])))
        .collect();
    page(json!(["delta", epochs, old, new]), &stream, n, token)
}
