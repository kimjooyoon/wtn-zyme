use crate::{R, Value, json, tranche::Step};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) mod graph;
mod lookup;
pub(crate) use lookup::Prefix;
pub(crate) use source::Origins;
mod source;

pub(crate) const GRAPH: &str = "graph:[nodes:[id,ir,mask]*,edges:[src,alias|call,dst]*]";
const KEYS: &str = "sorted:[key,id]*";

#[rustfmt::skip]
pub(crate) const STEPS: &[Step] = &[
    Step {
        id: 900, key: "feature_index.symbol_origin", name: "fx_origin",
        fields: &["defs:[id,module,pin,start,end_excl,[caller,site]|null]*","tokens:[id,byte]*"],
        tags: "fx_origin symbol definition macro call site source expansion",
        out: "trace per token:[id,module,pin,byte]*", after: None,
    },
    Step {
        id: 901, key: "feature_index.effect_path", name: "fx_effect",
        fields: &[GRAPH,"root"],
        tags: "fx_effect transitive capabilities write call path alias",
        out: "[mask,[[bit,path]...]] read=1 write=2 delegate=4", after: Some(900),
    },
    Step {
        id: 902, key: "feature_index.shape_invert", name: "fx_shape",
        fields: &["recipes:[id,input_types,[[type,linear_bool]...]]*","inputs:type_or_0*","need:[out_slot0,type_or_0]*"],
        tags: "fx_shape inverse recipe partial type linear resource borrowed output",
        out: "compatible_ids", after: None,
    },
    Step {
        id: 903, key: "feature_index.absence_reason", name: "fx_absence",
        fields: &[GRAPH,"removed:ids","unsupported:ids","allowed_mask","id"],
        tags: "fx_absence missing removed unsupported denied unknown policy",
        out: "[available|removed|unsupported|denied|unknown,missing_mask]", after: Some(901),
    },
    Step {
        id: 904, key: "feature_index.prefix_postings", name: "fx_prefix",
        fields: &[KEYS,"prefixes:str*"],
        tags: "fx_prefix sorted postings rank select interval terminal",
        out: "[first0,end_excl]*", after: None,
    },
    Step {
        id: 905, key: "feature_index.snapshot_cursor", name: "fx_cursor",
        fields: &[KEYS,"generation","prefix","take:1..32","cursor|null"],
        tags: "fx_cursor snapshot generation filter stable page continuation",
        out: "{page:[key,id]*,next:cursor|null}", after: Some(904),
    },
    Step {
        id: 906, key: "feature_index.context_slice", name: "fx_slice",
        fields: &[GRAPH,"root","known:edges","bytes:1..4096","reserve"],
        tags: "fx_slice marginal unknown subgraph budget reserved bytes",
        out: "{edges,more} budget includes envelope", after: Some(905),
    },
    Step {
        id: 907, key: "feature_index.cross_owner", name: "fx_owner",
        fields: &["modules:[id,owner,pin,path]*","live:[owner,pin]*","imports:[module,target]*","[path,pin]"],
        tags: "fx_owner module reexport pin fork revision importer",
        out: "[owner,importing_modules]|null", after: Some(900),
    },
    Step {
        id: 908, key: "feature_index.reader_epoch", name: "fx_epoch",
        fields: &["versions:[epoch,root]*","current","readers:[handle,epoch,root]*","released:handles"],
        tags: "fx_epoch reader rotation drain safe reclaim version",
        out: "{retain:epochs,drain:epochs}", after: Some(905),
    },
    Step {
        id: 909, key: "feature_index.typed_alias", name: "fx_alias",
        fields: &["live:[id,arity,mask]*","aliases:[opcode,id]*","[opcode,arity|null,mask|null]"],
        tags: "fx_alias overloaded opcode exact name arity effect signature",
        out: "{live:ids,matches:[id,arity,mask]*}", after: Some(902),
    },
];

pub(crate) fn run(name: &str, params: &[&Value]) -> R<Value> {
    match (name, params) {
        ("fx_origin", [defs, tokens]) => source::origin(defs, tokens),
        ("fx_effect", [g, root]) => graph::effect(g, root),
        ("fx_shape", [recipes, types, needs]) => lookup::shape(recipes, types, needs),
        ("fx_absence", [g, removed, unsupported, allow, key]) => {
            graph::absence(g, removed, unsupported, allow, key)
        }
        ("fx_prefix", [keys, prefixes]) => lookup::prefix(keys, prefixes),
        ("fx_cursor", [keys, epoch, filter, take, token]) => {
            lookup::cursor(keys, epoch, filter, take, token)
        }
        ("fx_slice", [g, root, known, bytes, reserve]) => {
            graph::slice(g, root, known, bytes, reserve)
        }
        ("fx_owner", [modules, live, imports, query]) => {
            source::owner(modules, live, imports, query)
        }
        ("fx_epoch", [versions, head, readers, released]) => {
            source::epoch(versions, head, readers, released)
        }
        ("fx_alias", [live, aliases, query]) => lookup::alias(live, aliases, query),
        _ => None,
    }
    .ok_or((27, 0))
}

pub(crate) type Id = u64;
pub(crate) const LIMIT: usize = 256;

pub(crate) fn row<const N: usize>(v: &Value) -> Option<&[Value; N]> {
    v.as_array()?.as_slice().try_into().ok()
}

pub(crate) fn list(v: &Value) -> Option<&[Value]> {
    let data = v.as_array()?;
    (data.len() <= LIMIT).then_some(data)
}

pub(crate) fn id(v: &Value) -> Option<Id> {
    v.as_u64().filter(|n| *n != 0)
}

pub(crate) fn mask(v: &Value) -> Option<u8> {
    v.as_u64().filter(|n| *n <= 7).map(|n| n as u8)
}

pub(crate) fn text(v: &Value) -> Option<&str> {
    let s = v.as_str()?;
    (!s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_graphic() && b != b'"' && b != b'\\'))
    .then_some(s)
}

pub(crate) fn ids(v: &Value) -> Option<BTreeSet<Id>> {
    let mut result = BTreeSet::new();
    for item in list(v)? {
        if !result.insert(id(item)?) {
            return None;
        }
    }
    Some(result)
}

pub(crate) fn pins(v: &Value) -> Option<BTreeMap<Id, Id>> {
    let mut result = BTreeMap::new();
    for entry in list(v)? {
        let [owner, pin] = row(entry)?;
        if result.insert(id(owner)?, id(pin)?).is_some() {
            return None;
        }
    }
    Some(result)
}

pub(crate) fn imports(v: &Value, nodes: &BTreeSet<Id>) -> Option<BTreeSet<(Id, Id)>> {
    let mut pairs = BTreeSet::new();
    for item in list(v)? {
        let [src, dst] = row(item)?;
        let (s, d) = (id(src)?, id(dst)?);
        if s == d || !nodes.contains(&s) || !nodes.contains(&d) || !pairs.insert((s, d)) {
            return None;
        }
    }
    Some(pairs)
}

pub(crate) fn page(domain: Value, data: &[Value], take: &Value, token: &Value) -> Option<Value> {
    let count = take.as_u64().filter(|n| (1..=32).contains(n))? as usize;
    let cursor = |offset: usize| {
        json!([
            offset,
            crate::library::hash(&json!([domain, count, offset]))
        ])
    };
    let start = if token.is_null() {
        0
    } else {
        let [at, _] = row(token)?;
        let index = id(at)? as usize;
        if index >= data.len() || !index.is_multiple_of(count) || cursor(index) != *token {
            return None;
        }
        index
    };
    let end = (start + count).min(data.len());
    let next = (end < data.len()).then(|| cursor(end));
    Some(json!({"page":&data[start..end],"next":next}))
}
