use super::{Result, Value, json};
use crate::{
    native::{duel::BUILD_LABELS, pipe},
    record::record,
};
use std::io::Read;

#[derive(Default)]
struct Stage {
    key: u64,
    parent: Option<usize>,
    elapsed: u64,
    peak: u64,
    nested: u64,
    closed: bool,
}

const LEGACY: [u64; 14] = [161, 163, 164, 1, 2, 3, 4, 5, 6, 165, 166, 167, 162, 160];
const HISTORICAL: [u64; 24] = [
    168, 169, 170, 171, 172, 173, 174, 175, 161, 163, 164, 1, 2, 3, 4, 5, 6, 165, 166, 167, 162,
    176, 177, 160,
];
const ORDER: [u64; 27] = [
    168, 169, 170, 171, 172, 173, 174, 175, 161, 163, 164, 1, 2, 3, 4, 5, 6, 178, 165, 179, 180,
    166, 167, 162, 176, 177, 160,
];
const TRIAL: [&str; 10] = [
    "trial.audit",
    "trial.frames",
    "trial.compiler",
    "trial.feedback",
    "trial.matrix",
    "trial.protocol",
    "trial.route",
    "trial.cost",
    "trial.fixtures",
    "trial.preview",
];

fn spec(key: u64) -> Result<(&'static str, Option<u64>)> {
    Ok(match key {
        1..=6 => (BUILD_LABELS[key as usize - 1], Some(164)),
        160 => ("test", None),
        161 => ("graph.original", None),
        162 => ("graph.execution", None),
        163 => ("graph.peers", Some(161)),
        164 => ("graph.pairs", Some(161)),
        165 => ("graph.plan", Some(161)),
        166 => ("graph.reference", Some(161)),
        167 => ("graph.external", Some(161)),
        168..=177 => (TRIAL[(key - 168) as usize], None),
        178 => ("ledger.duel", Some(164)),
        179 => ("ledger.review", Some(161)),
        180 => ("ledger.forecast", Some(161)),
        _ => return Err("queue_stage".into()),
    })
}

pub(super) fn read(source: impl Read, require: bool) -> Result<Value> {
    decode(source, require, None)
}

pub(super) fn release(source: impl Read, branch: bool) -> Result<Value> {
    decode(source, true, Some(branch))
}

fn decode(source: impl Read, require: bool, branch: Option<bool>) -> Result<Value> {
    let mut order = ORDER.as_slice();
    let raw = pipe::receive(source, 4096)?;
    let mut rows = Vec::<Stage>::with_capacity(ORDER.len());
    let mut open: Option<usize> = None;
    let mut failed = None;
    let mut next = 0;
    for bytes in raw.split_inclusive(|b| *b == 10) {
        if !bytes.ends_with(b"\n") || bytes.len() > 128 {
            return Err("queue_frame".into());
        }
        let v = record(bytes)?;
        let item = v.as_array().ok_or("queue_row")?;
        let key = v[0].as_u64().ok_or("queue_key")?;
        let (tag, parent) = spec(key)?;
        if v[1] != tag {
            return Err("queue_tag".into());
        }
        match item.as_slice() {
            [_, _] => {
                if next == 0 && key == 161 && branch.is_none() {
                    order = &LEGACY;
                }
                if (order.get(next) == Some(&6) && matches!(key, 165 | 178))
                    || (order.get(next) == Some(&175) && key == 161 && branch != Some(true))
                {
                    next += 1
                }
                if branch.is_none() && order.get(next) == Some(&178) && key == 165 {
                    order = &HISTORICAL;
                }
                if failed.is_some()
                    || (key == 175 && branch == Some(false))
                    || order.get(next) != Some(&key)
                    || open.map(|i| rows[i].key) != parent
                {
                    return Err("queue_order".into());
                }
                next += 1;
                rows.push(Stage {
                    key,
                    parent: open,
                    ..Stage::default()
                });
                open = Some(rows.len() - 1);
            }
            [_, _, code, time, rss] => {
                let pos = open.ok_or("queue_close")?;
                let stage = &mut rows[pos];
                let exit = code.as_u64().filter(|n| *n <= 255).ok_or("queue_exit")?;
                if stage.key != key || (failed.is_some() && exit == 0) {
                    return Err("queue_unwind".into());
                }
                if exit != 0 && failed.is_none() {
                    failed = Some((key, exit))
                }
                stage.elapsed = time.as_u64().ok_or("queue_elapsed")?;
                stage.peak = rss.as_u64().filter(|n| *n > 0).ok_or("queue_peak")?;
                stage.closed = true;
                open = stage.parent;
                let elapsed = stage.elapsed;
                if let Some(p) = open {
                    rows[p].nested = rows[p].nested.checked_add(elapsed).ok_or("queue_sum")?;
                }
            }
            _ => return Err("queue_shape".into()),
        }
    }
    let complete = failed.is_none() && open.is_none() && next == order.len();
    if require && !complete {
        return Err("queue_incomplete".into());
    }
    let mut active = Vec::with_capacity(3);
    while let Some(i) = open {
        active.push(rows[i].key);
        open = rows[i].parent;
    }
    let peak = rows
        .iter()
        .filter(|s| s.closed)
        .max_by_key(|s| s.peak)
        .map(|s| (s.key, s.peak));
    let cost = |s: &Stage| s.elapsed.saturating_sub(s.nested);
    let slow = rows
        .iter()
        .filter(|s| s.closed)
        .max_by_key(|s| cost(s))
        .map(|s| (s.key, cost(s)));
    let mut stages = Vec::with_capacity(rows.len());
    for s in rows.iter().filter(|s| s.closed) {
        let (tag, parent) = spec(s.key)?;
        stages.push((s.key, tag, parent, s.elapsed, s.peak, cost(s)));
    }
    Ok(json!([13,108,"queue",{
        "complete":complete,"failed":failed,"open_inner_first":active,"next_start":order.get(next),
        "max_self_ms":slow,"peak_rss_B":peak,
        "columns":["key","tag","parent","ms","peak_rss_B","ms_outside_children"],
        "rows":stages,"authority":[],"dispatch":false
    }]))
}

#[cfg(test)]
mod tests;
