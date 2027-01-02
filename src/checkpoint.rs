pub use crate::cutover::custody::evidence::{
    CustodyMessage, custody_appointments, custody_bound, custody_contract, custody_extended,
    custody_messages, custody_opening, opening_contract,
};
use crate::{R, Value, json, tranche::Step};

pub use crate::cutover::images::{cutover_compare, cutover_contract};
pub mod folded;
mod generated;

pub(crate) const STEPS: &[Step] = &[
    Step {
        id: 2220,
        key: "checkpoint.program",
        name: "pq_ir",
        fields: &["format:1"],
        tags: "pq_ir WTN checkpoint pq-floor pq-observe proof expiry counter arithmetic bytecode",
        out: "pinned WTN predicates and pure programs, trust validation external",
        after: None,
    },
    Step {
        id: 2221,
        key: "checkpoint.advance",
        name: "pq_advance",
        fields: &["1..64 [height,release,next_height,next_release] u64"],
        tags: "pq_advance WTN pq-floor checkpoint advance release successor rollback update revision",
        out: "one digit per row 0 hold 1 counters only, WTN must verify predecessor, pins, signatures and exact artifact",
        after: Some(2220),
    },
    Step {
        id: 2222,
        key: "checkpoint.observe",
        name: "pq_window",
        fields: &["1..64 [opened,issued,expires,checked,elapsed] u64 seconds"],
        tags: "pq_window WTN pq-observe checkpoint expiry observation clock replay elapsed monotonic",
        out: "one digit per row 0 pq_window 1 time only 2 pq_clock, WTN must verify live challenge and evidence",
        after: Some(2220),
    },
];

#[rustfmt::skip]
pub(crate) const ADVANCE: &[u8] = &[
    10,0,129,35,
    10,2,10,0,43,129,40,41,
    10,3,10,1,43,129,40,41,129,45,48,
];

#[rustfmt::skip]
pub(crate) const OBSERVE: &[u8] = &[
    1,211,254,255,255,255,255,255,255,10,0,35,
    10,1,10,0,35,41,10,3,10,1,35,41,10,2,10,3,43,129,35,41,
    1,44,1,0,0,0,0,0,0,10,2,10,0,43,35,41,
    10,2,10,0,43,10,4,43,129,35,41,129,45,
    10,0,1,212,254,255,255,255,255,255,255,35,130,45,32,48,
];

#[rustfmt::skip]
pub(crate) const QUORUM: &[u8] = &[
    134,10,0,35,
    10,1,129,35,41,10,3,10,1,35,41,10,2,10,3,35,41,192,10,2,35,41,
    10,3,10,5,40,41,
    10,0,134,40,
      10,4,128,40,10,2,131,35,41,10,1,10,2,192,36,130,34,131,38,129,32,35,41,41,
    133,10,0,35,10,4,10,2,40,41,42,41,
    10,0,130,40,10,0,132,35,42,10,1,131,40,10,2,131,40,41,42,41,129,45,48,
];

#[rustfmt::skip]
pub(crate) const APPOINT: &[u8] = &[
    10,0,129,35,142,10,0,35,41,
    10,1,129,35,41,10,3,10,1,35,41,10,2,10,3,35,41,192,10,2,35,41,
    10,3,10,4,40,41,
    131,10,0,35,10,3,10,2,40,42,41,
    10,0,132,40,10,0,133,40,42,10,0,137,40,42,129,129,40,46,
      10,1,131,40,10,2,131,40,41,42,41,
    10,0,138,40,129,129,40,46,
      10,2,131,35,10,1,10,2,192,36,130,34,131,38,129,32,35,41,42,41,
    129,45,48,
];

#[rustfmt::skip]
pub(crate) const IMAGES: &[u8] = &[
    10,0,10,1,37,10,2,37,10,3,37,10,4,37,10,5,37,10,6,37,10,7,37,10,8,37,
    4,128,40,129,45,5,129,40,10,0,10,1,37,10,2,37,10,3,37,129,40,129,45,130,32,45,32,48,
];

#[inline]
pub(crate) fn images(row: &[u64; 9]) -> R<u64> {
    generated::images(row).map(|[x]| x).ok_or((7, 0))
}

#[rustfmt::skip]
pub(crate) const OPENING: &[u8] = &[
    10,0,129,40,10,1,131,40,41,
    10,2,1,0,160,114,78,24,9,0,0,40,41,
    10,3,10,4,40,41,10,2,10,3,43,10,4,40,41,
    10,5,128,40,41,10,6,128,40,41,10,7,128,40,41,10,8,128,40,41,10,9,128,40,41,129,45,48,
];

#[inline]
pub(crate) fn opening(row: &[u64; 10]) -> R<u64> {
    generated::opening(row).map(|[x]| x).ok_or((7, 0))
}

#[inline]
pub(crate) fn appoint(row: &[u64; 5]) -> R<u64> {
    generated::appoint(row).map(|[x]| x).ok_or((7, 0))
}

#[inline]
pub(crate) fn quorum(row: &[u64; 6]) -> R<u64> {
    generated::quorum(row).map(|[x]| x).ok_or((7, 0))
}

pub fn ir() -> Value {
    json!({
        "wtn":["de9c5e5fae9b80c1954492834ef4407e224d518f","src/bin/wtn-asset/pq/gates.rs",
            "89c3fd7f5bcf37fd0e085bfc5d1259bf06e189360b2783889d56c4548e78e282"],
        "pq_advance":[ADVANCE,STEPS[1].fields,["hold","counters_only"]],
        "pq_window":[OBSERVE,STEPS[2].fields,["pq_window","time_only","pq_clock"]],
        "proof":"proof/ledger/checkpoint.smt2","scope":"arithmetic_only","validates":[],
        "requires":["wtn-asset pq transition.floor","wtn-asset pq transition.floor.observe"],
        "current":null,"authority":[],"retry":false
    })
}

#[inline]
pub fn advance(row: &[u64; 4]) -> R<u64> {
    generated::advance(row).map(|[x]| x).ok_or((7, 0))
}

#[inline]
pub fn observe(row: &[u64; 5]) -> R<u64> {
    generated::observe(row).map(|[x]| x).ok_or((7, 0))
}

pub(crate) fn batch<const N: usize>(
    arg: &Value,
    rule: fn(&[u64; N]) -> R<u64>,
    digits: &[u8],
) -> R<Value> {
    let rows = arg.as_array().ok_or((27, 0))?;
    if !(1..=64).contains(&rows.len()) {
        return Err((4, rows.len()));
    }
    let mut codes = [0u8; 64];
    for (i, row) in rows.iter().enumerate() {
        let words = row.as_array().filter(|v| v.len() == N).ok_or((27, i))?;
        let mut args = [0; N];
        for (w, d) in words.iter().zip(&mut args) {
            *d = w.as_u64().ok_or((27, i))?;
        }
        codes[i] = *digits.get(rule(&args)? as usize).ok_or((31, i))?;
    }
    let codes = std::str::from_utf8(&codes[..rows.len()]).map_err(|_| (31, 0))?;
    Ok(json!({"codes":codes,"current":null,"verified":false,"retry":false}))
}

pub(crate) fn run(op: &str, args: &[&Value]) -> R<Value> {
    match (op, args) {
        ("pq_ir", [v]) if v.as_u64() == Some(1) => Ok(ir()),
        ("pq_advance", [rows]) => batch(rows, advance, b"012"),
        ("pq_window", [rows]) => batch(rows, observe, b"012"),
        _ => Err((27, 0)),
    }
}
