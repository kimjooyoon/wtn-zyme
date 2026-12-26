use super::{Digest, R, Sample, Sha256, Trials, Value, json, keys, list, n, parse, pin, trials};
use std::sync::OnceLock;

type Key = [u8; 32];

fn key(v: &Value) -> R<Key> {
    if !pin(v, 64) {
        return Err((27, 0));
    }
    let mut bytes = [0; 32];
    hex::decode_to_slice(v.as_str().ok_or((27, 0))?, &mut bytes).map_err(|_| (27, 0))?;
    Ok(bytes)
}

pub(super) struct Evidence {
    revision: String,
    buyer: u64,
    steps: u64,
    action: u64,
    request: Key,
    wire: Key,
    reply: Key,
    ledger: Key,
    bytes: u64,
}

impl Evidence {
    pub(super) fn read(row: &Value, label: &Value, revision: &Value) -> R<Self> {
        let pair = &row["pair"];
        Ok(Self {
            revision: revision.as_str().ok_or((31, 0))?.to_owned(),
            buyer: n(&parse(order!("purchase.cases"))?["roles"][1])?,
            steps: n(&label[1])?,
            action: n(&label[2])?,
            request: key(&pair[0])?,
            wire: key(&pair[1])?,
            reply: key(&pair[2])?,
            ledger: key(&pair[3])?,
            bytes: n(&row["size"][3])?,
        })
    }
}

pub struct Approval<'a> {
    pub wtn: &'a str,
    pub buyer: u64,
    pub steps: u64,
    pub action: u64,
    pub opening: &'a [u8],
}

struct Bound {
    trial: &'static Trials,
    sample: &'static Sample,
    evidence: &'static Evidence,
    bytes: Vec<u8>,
    selected: bool,
}

fn policy() -> &'static [Key; 2] {
    static PINS: OnceLock<[Key; 2]> = OnceLock::new();
    PINS.get_or_init(|| {
        [order!("span"), order!("sequence")].map(|spec| Sha256::digest(spec.as_bytes()).into())
    })
}

fn frame(approval: &Approval<'_>, sample: &Sample, evidence: &Evidence) -> R<Vec<u8>> {
    let data = approval.opening;
    let size = data.len();
    if !(119..=65534).contains(&size) || size as u64 + 2 != evidence.bytes {
        return Err((4, 0));
    }
    let [open, sequence] = policy();
    if data[..4] != ((size - 4) as u32).to_le_bytes()
        || data[4..8] != [0x93, 3, 23, 0xc6]
        || data[8..12] != ((size - 12) as u32).to_be_bytes()
        || data[12..44] != *open
        || data[76..108] != evidence.ledger
        || u16::from_le_bytes([data[108], data[109]]) as u64 != sample.orders
    {
        return Err((31, 0));
    }
    let mut wire = Vec::with_capacity(size + 2);
    wire.extend_from_slice(&((size - 2) as u32).to_le_bytes());
    wire.extend_from_slice(&[0x93, 3, 25, 0xc6]);
    wire.extend_from_slice(&((size - 10) as u32).to_be_bytes());
    wire.extend_from_slice(sequence);
    wire.extend_from_slice(&data[44..110]);
    wire.extend_from_slice(&[(approval.steps - 1) as u8, approval.action as u8]);
    wire.extend_from_slice(&data[110..]);
    if Key::from(Sha256::digest(&wire)) != evidence.wire {
        return Err((31, 1));
    }
    Ok(wire)
}

fn bind(metric: u64, a: &Approval<'_>, request: Key) -> R<Bound> {
    let bit = keys()?.iter().position(|v| *v == metric).ok_or((27, 1))?;
    if !(2..=256).contains(&a.steps) || a.action > 1 || a.wtn.len() != 40 {
        return Err((27, 2));
    }
    let mut matches = trials()?.iter().flat_map(|trial| {
        trial.samples.iter().filter_map(move |s| {
            let e = s.sequence.as_ref()?;
            (e.request == request
                && e.revision == a.wtn
                && e.buyer == a.buyer
                && e.steps == a.steps
                && e.action == a.action)
                .then_some((trial, s, e))
        })
    });
    let (trial, sample, evidence) = matches.next().ok_or((36, 0))?;
    if matches.next().is_some() {
        return Err((31, 2));
    }
    Ok(Bound {
        trial,
        sample,
        evidence,
        bytes: frame(a, sample, evidence)?,
        selected: sample.chosen & (1 << bit) != 0,
    })
}

impl Bound {
    fn execute(self, host: impl FnOnce([u64; 3], &[u8]) -> R<Vec<u8>>) -> R<Option<Vec<u8>>> {
        if !self.selected {
            return Ok(None);
        }
        let reply = host([3, self.evidence.buyer, 3], &self.bytes)?;
        if reply.len() as u64 != self.sample.reply
            || Key::from(Sha256::digest(&reply)) != self.evidence.reply
        {
            return Err((31, 3));
        }
        Ok(Some(reply))
    }
}

pub fn execute(
    metric: u64,
    approval: &Approval<'_>,
    rpc: &[u8],
    host: impl FnOnce([u64; 3], &[u8]) -> R<Vec<u8>>,
) -> R<Option<Vec<u8>>> {
    if rpc.is_empty() || rpc.len() > 1 << 20 {
        return Err((4, 1));
    }
    bind(metric, approval, Sha256::digest(rpc).into())?.execute(host)
}

pub(crate) fn lower(args: &[Value]) -> R<Vec<Value>> {
    let [metric, consent, bytes] = args else {
        return Err((27, 0));
    };
    let [wtn, buyer, steps, action, request] = list(consent)? else {
        return Err((27, 2));
    };
    let encoded = bytes.as_str().filter(|s| s.len() <= 131068).ok_or((4, 3))?;
    let opening = hex::decode(encoded).map_err(|_| (27, 3))?;
    let approval = Approval {
        wtn: wtn.as_str().ok_or((27, 2))?,
        buyer: n(buyer)?,
        steps: n(steps)?,
        action: n(action)?,
        opening: &opening,
    };
    let bound = bind(n(metric)?, &approval, key(request)?)?;
    let s = bound.sample;
    let target = if bound.selected { s.mode } else { 0 };
    let mut rows = vec![
        json!([target, s.mode, s.index, metric, steps, action]),
        json!(["scope", s.scope, bound.trial.record["source"]]),
    ];
    if bound.selected {
        rows.push(json!([
            "expect",
            s.reply,
            hex::encode(bound.evidence.reply)
        ]));
        rows.push(json!(["frame", [3, buyer, 3], hex::encode(bound.bytes)]));
    } else {
        rows.push(json!(["retain", [62, 6, metric, s.mode, s.index]]));
    }
    Ok(rows)
}
