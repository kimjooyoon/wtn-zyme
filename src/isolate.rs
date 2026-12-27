use crate::{R, Value, json, library::hash, tranche::Step};
use std::collections::{BTreeMap, BTreeSet};

mod batch;
pub use batch::Epochs;
mod readers;
mod scan;

const MAX: usize = 256;
const ROOT: &str = "root:[view,rev,[[key,part,group,value]...]]";
const HOST: &str = "host:[view,reader,slot,generation]";
const HANDLE: &str = "handle:[rev,sha256]";
const CURSOR: &str = "cursor:[position,sha256]";
const KEYS: &str = "keys:uint*";

#[rustfmt::skip]
pub(crate) const STEPS: &[Step] = &[
    Step { id:960, key:"reader_isolation.shared_snapshot", name:"epoch_share", fields:&[ROOT,"hosts:[view,reader,slot,generation]*"], tags:"epoch_share shared snapshot reader handles fanout", out:"[revision,handles]", after:None },
    Step { id:961, key:"reader_isolation.snapshot_multi_get", name:"epoch_get", fields:&[ROOT,HOST,HANDLE,KEYS], tags:"epoch_get pinned duplicate ordered missing keys", out:"[revision,rows|null,missing_keys]", after:Some(960) },
    Step { id:962, key:"reader_isolation.page_continuation", name:"epoch_page", fields:&[ROOT,HOST,HANDLE,"cursor|null","take:1..256"], tags:"epoch_page continuation sorted pinned scan", out:"[revision,rows,next_cursor|null]", after:Some(960) },
    Step { id:963, key:"reader_isolation.range_preview", name:"epoch_range", fields:&[ROOT,HOST,HANDLE,"[start,end)","budget_bytes"], tags:"epoch_range half open count first hit result bytes", out:"[revision,count,first_key|null,bytes,fits]", after:Some(960) },
    Step { id:964, key:"reader_isolation.indexed_projection", name:"epoch_project", fields:&[ROOT,HOST,HANDLE,"[group,part|null]","columns:(part|group|value)*"], tags:"epoch_project secondary index filter columns same root", out:"[revision,[[key,values]...]]", after:Some(960) },
    Step { id:965, key:"reader_isolation.read_after_ack", name:"epoch_ack", fields:&[HOST,"ack:[view,rev]","roots:[view,rev,rows]*"], tags:"epoch_ack read after commit wait visible revision", out:"[ready,handle]|[wait,revision]", after:Some(960) },
    Step { id:966, key:"reader_isolation.snapshot_delta", name:"epoch_delta", fields:&[HOST,"old:[root,handle]","new:[root,handle]",KEYS], tags:"epoch_delta watched added changed removed rows", out:"from to added changed removed", after:Some(961) },
    Step { id:967, key:"reader_isolation.expired_cursor_recovery", name:"epoch_recover", fields:&[ROOT,HOST,"saved_handle",CURSOR], tags:"epoch_recover expired slot generation resume restart", out:"[resume|restart,handle,cursor|null]", after:Some(962) },
    Step { id:968, key:"reader_isolation.partitioned_summary", name:"epoch_summary", fields:&[ROOT,HOST,HANDLE,"partitions:uint*","groups:uint*"], tags:"epoch_summary pinned partition groups counts totals", out:"[revision,[[group,count,total]...]]", after:Some(960) },
    Step { id:969, key:"reader_isolation.reader_handoff", name:"epoch_handoff", fields:&["roots:[view,rev,rows]*","out:[host,handle,cursor|null]*","in:(host|null)*"], tags:"epoch_handoff replacement readers pinned epoch release", out:"replacements release_revisions", after:Some(960) },
];

fn list(v: &Value, min: usize, max: usize) -> Option<&[Value]> {
    let a = v.as_array()?;
    (min..=max).contains(&a.len()).then_some(a)
}

fn num(v: &Value) -> Option<u64> {
    v.as_u64().filter(|n| *n <= 1_000_000_000)
}

fn positive(v: &Value) -> Option<u64> {
    num(v).filter(|n| *n > 0)
}

fn pair(v: &Value) -> Option<(&Value, &Value)> {
    let [a, b] = v.as_array()?.as_slice() else {
        return None;
    };
    Some((a, b))
}

fn fingerprint(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

type Row = [u64; 4];
type Host = [u64; 4];

fn host(v: &Value) -> Option<Host> {
    let [view, reader, slot, generation] = v.as_array()?.as_slice() else {
        return None;
    };
    Some([
        positive(view)?,
        positive(reader)?,
        positive(slot)?,
        positive(generation)?,
    ])
}

struct Root {
    view: u64,
    rev: u64,
    rows: BTreeMap<u64, Row>,
    seal: String,
}

impl Root {
    fn load(v: &Value) -> Option<Self> {
        let [view, rev, items] = v.as_array()?.as_slice() else {
            return None;
        };
        let view = positive(view)?;
        let rev = positive(rev)?;
        let mut rows = BTreeMap::new();
        for item in list(items, 0, MAX)? {
            let [k, p, g, n] = item.as_array()?.as_slice() else {
                return None;
            };
            let row = [num(k)?, num(p)?, num(g)?, num(n)?];
            if rows.insert(row[0], row).is_some() {
                return None;
            }
        }
        let seal = hash(&json!([
            "root/1",
            view,
            rev,
            rows.values().collect::<Vec<_>>()
        ]));
        Some(Self {
            view,
            rev,
            rows,
            seal,
        })
    }

    fn handle(&self, owner: Host) -> Option<Value> {
        if self.view != owner[0] {
            return None;
        }
        Some(json!([
            self.rev,
            hash(&json!(["reader/1", self.seal, owner]))
        ]))
    }

    fn pinned(image: &Value, owner: Host, handle: &Value) -> Option<Self> {
        let root = Self::load(image)?;
        (&root.handle(owner)? == handle).then_some(root)
    }

    fn cursor(&self, handle: &Value, pos: usize) -> Value {
        if pos == self.rows.len() {
            Value::Null
        } else {
            json!([pos, hash(&json!(["scan/1", handle, pos]))])
        }
    }

    fn position(&self, handle: &Value, cursor: &Value) -> Option<usize> {
        if cursor.is_null() {
            return Some(0);
        }
        let (pos, _) = pair(cursor)?;
        let pos = positive(pos)? as usize;
        (pos < self.rows.len() && self.cursor(handle, pos) == *cursor).then_some(pos)
    }
}

impl Root {
    fn read(&self, name: &str, handle: &Value, args: &[&Value]) -> Option<Value> {
        match (name, args) {
            ("epoch_get", [keys]) => self.lookup(keys),
            ("epoch_page", [cursor, take]) => self.page(handle, cursor, take),
            ("epoch_range", [span, budget]) => self.range(span, budget),
            ("epoch_project", [filter, columns]) => self.project(filter, columns),
            ("epoch_summary", [partitions, groups]) => self.summary(partitions, groups),
            _ => None,
        }
    }
}

fn preview(name: &str, params: &[&Value]) -> Option<Value> {
    match (name, params) {
        ("epoch_share", [root, readers]) => readers::share(&Root::load(root)?, readers),
        ("epoch_ack", [owner, ack, roots]) => {
            readers::after_ack(host(owner)?, ack, &readers::images(roots)?)
        }
        ("epoch_delta", [owner, old, new, keys]) => scan::delta(host(owner)?, old, new, keys),
        ("epoch_recover", [root, owner, saved, cursor]) => {
            readers::recover(&Root::load(root)?, host(owner)?, saved, cursor)
        }
        ("epoch_handoff", [roots, outgoing, incoming]) => {
            readers::handoff(&readers::images(roots)?, outgoing, incoming)
        }
        (_, [image, owner, handle, args @ ..]) => {
            let root = Root::pinned(image, host(owner)?, handle)?;
            root.read(name, handle, args)
        }
        _ => None,
    }
}

pub(crate) fn run(name: &str, params: &[&Value]) -> R<Value> {
    preview(name, params).ok_or((27, 0))
}
