use super::{Data, Result, Value, check, digest, json, number, page, push, reject};
use std::collections::BTreeSet;

pub(super) fn graph(data: &Data, mask: usize) -> Result<Value> {
    let mut nodes = vec![];
    let mut edges = vec![];
    for k in 0..data.paths.len() {
        let dirty = (mask >> k) & 1;
        nodes.push(json!([1 + k, data.pin + dirty, dirty * 4]));
    }
    for (i, t) in data.nodes.iter().enumerate() {
        nodes.push(json!([i + 100, i + 100, t[2]]));
        let bits = number(&t[1])?;
        for k in 0..data.paths.len() {
            if bits & (1 << k) != 0 {
                edges.push(json!([i + 100, "call", k + 1]));
            }
        }
    }
    Ok(json!([nodes, edges]))
}

fn set(jobs: &mut Vec<Value>, data: &Data, old: &Value, mask: usize) -> Result<()> {
    let new = graph(data, mask)?;
    let touched = data.hit(mask)?;
    let files: Vec<_> = (1..=data.paths.len())
        .filter(|k| mask & (1 << (k - 1)) != 0)
        .collect();
    let all: Vec<_> = files.iter().chain(&touched).collect();
    let clients: Vec<_> = (100..100 + data.nodes.len()).collect();
    let links: Vec<_> = old[1]
        .as_array()
        .ok_or("lookup_edges")?
        .iter()
        .map(|r| json!([r[0], r[2]]))
        .collect();
    let pins = |g: &Value| -> Result<Vec<_>> {
        Ok(g[0]
            .as_array()
            .ok_or("lookup_nodes")?
            .iter()
            .map(|n| json!([n[0], n[1]]))
            .collect())
    };
    push(
        jobs,
        "fd_cut",
        json!([old, new, clients]),
        json!({"added":[],"removed":[],"affected":all,"roots":touched}),
    );
    push(
        jobs,
        "fd_peers",
        json!([pins(old)?, pins(&new)?, links]),
        json!({"changed":files,"affected":all}),
    );
    let mut wider = vec![];
    let mut witnesses = vec![];
    let mut goals = vec![];
    let mut survivors = vec![];
    let mut live = vec![];
    let mut retired = vec![];
    let mut before = vec![];
    let mut after = vec![];
    let mut moves = vec![];
    let mut fields = vec![];
    let mut update = vec![];
    for &id in &clients {
        let t = &data.nodes[id - 100];
        let anchor = number(&t[1])?;
        let bits = anchor & mask;
        check((bits != 0) == touched.contains(&id), "lookup_binding")?;
        if bits != 0 {
            let first = bits.trailing_zeros() + 1;
            wider.push(json!([id, [[4, [id, first]]]]));
        } else {
            survivors.push(id);
        }
        let inputs: Vec<_> = (1..=data.paths.len())
            .filter(|k| anchor & (1 << (k - 1)) != 0)
            .collect();
        witnesses.push(json!([id, id, t[2], inputs]));
        goals.push(json!([id, t[2], inputs]));
        before.push(json!([id, id, t[0]]));
        if bits != 0 {
            let next = format!("pending/{}", t[0].as_str().ok_or("lookup_task")?);
            moves.push(json!([id, t[0], next]));
            after.push(json!([id, id, next]));
            retired.push(json!([id, null]));
        } else {
            live.push(id);
            after.push(json!([id, id, t[0]]));
        }
        fields.push(json!([id, 16, true, null]));
        update.push(json!([id, if bits != 0 { 8 } else { 32 }, true, null]));
    }
    push(jobs, "fd_widen", json!([old, new, clients]), json!(wider));
    push(
        jobs,
        "fd_evidence",
        json!([old, new, witnesses, goals]),
        json!(survivors),
    );
    push(
        jobs,
        "fd_rename",
        json!([before, after]),
        json!({"moves":moves,"added":[],"removed":[]}),
    );
    push(
        jobs,
        "fd_schema",
        json!([fields, update]),
        json!([
            if touched.is_empty() {
                "additive"
            } else {
                "breaking"
            },
            touched
        ]),
    );
    for &id in &clients {
        let expected = if touched.contains(&id) {
            json!(["retired", [id], null])
        } else {
            json!(["live", [id], id])
        };
        push(jobs, "fd_retired", json!([live, retired, id]), expected);
    }
    let patch = |keys: &[usize], undo: bool| {
        let mut updates = vec![];
        for &id in keys {
            let (a, b) = ([data.pin, 0], [data.pin + 1, 4]);
            updates.push(if undo {
                json!([id, b, a])
            } else {
                json!([id, a, b])
            });
        }
        json!([updates, []])
    };
    let edit = patch(&files, false);
    push(
        jobs,
        "fd_inverse",
        json!([old, edit, patch(&files, true)]),
        json!({"restored":true,"root":digest(old)?}),
    );
    let mid = files.len() / 2;
    push(
        jobs,
        "fd_parallel",
        json!([
            old,
            patch(&files[..mid], false),
            patch(&files[mid..], false)
        ]),
        json!({"commutes":true,"root":digest(&new)?}),
    );
    if !files.is_empty() {
        push(
            jobs,
            "fd_parallel",
            json!([old, edit, edit]),
            json!({"commutes":false,"root":null}),
        );
        reject(jobs, "fd_inverse", json!([old, edit, edit]));
    }
    let prev = data.hit((mask + data.affected.len() - 1) % data.affected.len())?;
    let a: BTreeSet<_> = prev.iter().copied().collect();
    let b: BTreeSet<_> = touched.iter().copied().collect();
    let events: Vec<_> = a
        .difference(&b)
        .map(|k| json!(["remove", k]))
        .chain(b.difference(&a).map(|k| json!(["add", k])))
        .collect();
    let epochs = json!([mask + 1, mask + 2]);
    page(
        jobs,
        "fd_resume",
        json!([epochs, prev, touched]),
        json!(["delta", epochs, prev, touched]),
        json!(events),
        2,
    )
}

pub(super) fn append(jobs: &mut Vec<Value>, data: &Data) -> Result<()> {
    let old = graph(data, 0)?;
    for mask in 0..data.affected.len() {
        set(jobs, data, &old, mask)?;
    }
    for (op, args) in [
        (
            "fd_rename",
            json!([[[100, 1, "wtn/balance"]], [[100, 2, "wtn/balance"]]]),
        ),
        ("fd_schema", json!([[], [[100, 7, true, null]]])),
        ("fd_widen", json!([old, old, [99]])),
        ("fd_cut", json!([old, old, [99]])),
        ("fd_retired", json!([[], [[100, 101], [101, 100]], 100])),
        (
            "fd_parallel",
            json!([old, [[[1, [1, 2], null]], []], [[], []]]),
        ),
        ("fd_peers", json!([[[1, 1]], [[1, 2]], [[100, 1]]])),
        ("fd_evidence", json!([old, old, [[1, 100, 1, [99]]], []])),
    ] {
        reject(jobs, op, args);
    }
    Ok(())
}
