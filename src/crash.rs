use crate::{R, Value, json, library::hash, tranche::Step};
use std::collections::{BTreeMap, BTreeSet};

mod log;
mod replay;
use log::Log;

const LOG: &str = "[seen,flushed,[[group,intent_or_0,bytes,hex]...]] u16x3 marker=0+count_be16";
const HISTORY: &str = "lineage_sha256";
const ROOT: &str = "[lineage,end,root_sha256]";
const BUILD: &str = "[more|done,visible_hex,cursor|null,seal]";
const OFFSETS: &str = "[intent,end_exclusive]*";

#[rustfmt::skip]
pub(crate) const STEPS: &[Step] = &[
    Step{id:880,key:"crash_replay.durable_prefix",name:"crash_prefix",fields:&[LOG],tags:"crash_prefix flush frame boundary durable tail",out:"[prefix,safe,ignored]|quarantine",after:None},
    Step{id:881,key:"crash_replay.gap_quarantine",name:"crash_gap",fields:&[LOG],tags:"crash_gap interior corrupt length first bad offset",out:"[clean,safe]|[quarantine,offset,reason]",after:Some(880)},
    Step{id:882,key:"crash_replay.missing_reply_resolution",name:"crash_reply",fields:&[LOG,"[group,intent]"],tags:"crash_reply lookup intent result uncertain no retry",out:"[recorded|hold,hex|null,false]|quarantine",after:Some(880)},
    Step{id:883,key:"crash_replay.action_resume_frontier",name:"crash_frontier",fields:&[LOG,"ack_ids","[id,pure|read|effect,parents]*"],tags:"crash_frontier sparse acknowledgements followup dependencies",out:"[frontier,accepted,ready,blocked,held]|hold|quarantine",after:Some(882)},
    Step{id:884,key:"crash_replay.group_recovery",name:"crash_group",fields:&[LOG,HISTORY],tags:"crash_group atomic commit marker withhold partial writes",out:"[visible_hex,offsets,withheld,checkpoint]|quarantine",after:Some(880)},
    Step{id:885,key:"crash_replay.checkpoint_selection",name:"crash_checkpoint",fields:&[LOG,HISTORY,"[[lineage,end,root_sha256],selected_bool]*"],tags:"crash_checkpoint select compatible root suffix offset",out:"[lineage,end,root_sha256]|quarantine",after:Some(880)},
    Step{id:886,key:"crash_replay.suffix_deduplication",name:"crash_suffix",fields:&[LOG,HISTORY,ROOT],tags:"crash_suffix watermark overlapping groups deduplicate intents",out:"group_ids|quarantine",after:Some(885)},
    Step{id:887,key:"crash_replay.bounded_rebuild",name:"crash_rebuild",fields:&[LOG,HISTORY,ROOT,"cursor:[group_index,staged_count,seal]|null","members:1..64"],tags:"crash_rebuild cursor budget stage suspend resume",out:BUILD,after:Some(886)},
    Step{id:888,key:"crash_replay.recovery_difference",name:"crash_diff",fields:&["serial_hex","reopen_hex",OFFSETS],tags:"crash_diff divergent intent byte ranges offsets",out:"[intent|null,first,end_exclusive]*",after:Some(884)},
    Step{id:889,key:"crash_replay.reopen_decision",name:"crash_open",fields:&[LOG,HISTORY,ROOT,BUILD,"serial_hex","first_hex","second_hex"],tags:"crash_open finished rebuild two reopens compare serial",out:"[stable,hex]|hold|quarantine",after:Some(887)},
];

const LIMIT: usize = 64;
const IMAGE: usize = 1024;

fn rows(v: &Value) -> Option<&[Value]> {
    v.as_array().map(Vec::as_slice).filter(|r| r.len() <= LIMIT)
}

fn number(v: &Value) -> Option<usize> {
    usize::try_from(v.as_u64()?).ok()
}

fn id(v: &Value) -> Option<u16> {
    u16::try_from(v.as_u64()?).ok().filter(|&n| n > 0)
}

fn bytes(v: &Value) -> Option<Vec<u8>> {
    let hex = v.as_str()?;
    if hex.len() > 2 * IMAGE || hex.bytes().any(|b| b.is_ascii_uppercase()) {
        return None;
    }
    hex::decode(hex).ok()
}

fn ids(v: &Value) -> Option<BTreeSet<u16>> {
    let mut seen = BTreeSet::new();
    for entry in rows(v)? {
        if !seen.insert(id(entry)?) {
            return None;
        }
    }
    Some(seen)
}

fn frontier(log: &Log, ack: &Value, graph: &Value) -> Option<Value> {
    let ack = ids(ack)?;
    let mut effects = BTreeSet::new();
    let mut known = BTreeSet::new();
    let mut satisfied = BTreeSet::new();
    let mut ready = Vec::new();
    let mut held = Vec::new();
    let mut blocked = Vec::new();
    let mut edges = 0;
    for row in rows(graph)? {
        let [key, kind, parents] = rows(row)? else {
            return None;
        };
        let key = id(key)?;
        let effect = match kind.as_str()? {
            "effect" => true,
            "pure" | "read" => false,
            _ => return None,
        };
        let deps = ids(parents)?;
        edges += deps.len();
        if !deps.is_subset(&known) || !known.insert(key) || edges > 256 {
            return None;
        }
        if effect {
            effects.insert(key);
        }
        let missing = deps.difference(&satisfied).copied().collect::<Vec<_>>();
        let accepted = if effect {
            log.results.contains_key(&key)
        } else {
            ack.contains(&key)
        };
        if !missing.is_empty() {
            blocked.push((key, missing));
        } else if accepted {
            satisfied.insert(key);
        } else if effect {
            held.push(key);
        } else {
            ready.push(key);
        }
    }
    if !ack.is_subset(&known)
        || !log
            .results
            .keys()
            .chain(log.pending.iter())
            .all(|i| effects.contains(i))
    {
        return None;
    }
    if let Some(lost) = ack
        .intersection(&effects)
        .find(|&i| !log.results.contains_key(i))
    {
        return Some(json!(["hold", "missing_commit", lost]));
    }
    let mut accepted = ack;
    accepted.extend(log.results.keys());
    Some(json!(["frontier", accepted, ready, blocked, held]))
}

fn difference(serial: &Value, reopened: &Value, offsets: &Value) -> Option<Value> {
    let serial = bytes(serial)?;
    let reopened = bytes(reopened)?;
    let mut start = 0;
    let mut seen = BTreeSet::new();
    let mut ranges = Vec::new();
    for row in rows(offsets)? {
        let [intent, end] = rows(row)? else {
            return None;
        };
        let intent = id(intent)?;
        let end = number(end)?;
        if !seen.insert(intent) || end <= start || end > serial.len() {
            return None;
        }
        let mut changed = (start..end).filter(|&i| reopened.get(i) != serial.get(i));
        if let Some(first) = changed.next() {
            ranges.push((
                Some(intent),
                first,
                changed.next_back().unwrap_or(first) + 1,
            ));
        }
        start = end;
    }
    if start != serial.len() {
        return None;
    }
    if reopened.len() > start {
        ranges.push((None, start, reopened.len()));
    }
    Some(json!(ranges))
}

type Results = BTreeMap<u16, (u16, Vec<u8>)>;

fn response(results: &Results, request: &Value) -> Option<Value> {
    let [key, intent] = rows(request)? else {
        return None;
    };
    let (key, intent) = (id(key)?, id(intent)?);
    Some(match results.get(&intent) {
        Some((group, reply)) if *group == key => {
            json!(["recorded", hex::encode(reply), false])
        }
        _ => json!(["hold", null, false]),
    })
}

pub(crate) struct Replies(Result<Results, (usize, &'static str)>);

impl Replies {
    pub(crate) fn parse(input: &Value) -> Option<Self> {
        Some(Self(Log::scan(input)?.map(|log| log.results)))
    }
    pub(crate) fn query(&self, request: &Value) -> Option<Value> {
        match &self.0 {
            Ok(results) => response(results, request),
            Err((at, reason)) => Some(json!(["quarantine", at, reason])),
        }
    }
}

fn decide(name: &str, args: &[&Value]) -> Option<Value> {
    if let ("crash_diff", [serial, reopened, offsets]) = (name, args) {
        return difference(serial, reopened, offsets);
    }
    let (stream, rest) = args.split_first()?;
    let log = match Log::scan(stream)? {
        Ok(log) => log,
        Err((at, reason)) => return Some(json!(["quarantine", at, reason])),
    };
    match (name, rest) {
        ("crash_prefix", []) => Some(json!(["prefix", log.safe, log.ignored])),
        ("crash_gap", []) => Some(json!(["clean", log.safe])),
        ("crash_reply", [request]) => response(&log.results, request),
        ("crash_frontier", [ack, graph]) => frontier(&log, ack, graph),
        _ => replay::decide(&log, name, rest),
    }
}

pub(crate) fn run(name: &str, params: &[&Value]) -> R<Value> {
    decide(name, params).ok_or((27, 0))
}
