use super::{
    BAD, Digest, INDEX, LIVE, R, REVISION, SUITE, Serialize, SerializeStruct, Serializer, Sha256,
    Value, decoded, field, json, prompt, review,
};
use crate::checkpoint::{QUORUM, quorum};
use std::{
    collections::BTreeSet,
    io::{BufRead, Read},
};

mod appointments;
pub(super) mod opening;
pub use appointments::custody_extended;
pub(super) use appointments::extended_hint;
pub use opening::{custody_bound, custody_opening, opening_contract};

const TRUST: [&str; 10] = [
    "version",
    "algorithm",
    "chain",
    "genesis",
    "policy",
    "purpose",
    "start",
    "end",
    "threshold",
    "keys",
];
const CAPS: [usize; 5] = [4096, prompt::LIMIT, 4096, 262144, 524288];

pub(super) fn discovery() -> Value {
    json!({"source":[17,88],"suite":SUITE,"checks":"seven_pinned_messages_only","extended":[17,88,1],"opening_archive":[17,88,2]})
}

pub fn custody_contract() -> Value {
    let mut out = discovery();
    let detail = json!({"wtn":REVISION,
        "argv":["external_candidate_sha256[6]","retained_challenge_sha256"],
        "stdin":"compact_sorted_json_lf","records":["statement","exact_prompt","report",
            ["per_role","trust","[[key_index,signature_base64]]"],"eof"],
        "roles":LIVE,"slots":INDEX,"caps_B_including_lf":CAPS,
        "trust_digest_order":TRUST,"keys":"base64","index_base":0,
        "proof":"proof/ledger/custody_quorum.smt2",
        "ir":["role threshold members signatures archived_or_zero reported",QUORUM],
        "current":null,"sign":false,"retry":false,"authority":[]});
    for (key, value) in detail.as_object().unwrap() {
        out[key] = value.clone();
    }
    out
}

pub struct CustodyMessage {
    pub keys: Vec<Vec<u8>>,
    pub signatures: Vec<(usize, Vec<u8>)>,
    pub message: Vec<u8>,
}

struct Ordered<'a>(&'a Value);

impl Serialize for Ordered<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut fields = s.serialize_struct("Trust", TRUST.len())?;
        for name in TRUST {
            fields.serialize_field(name, &self.0[name])?;
        }
        fields.end()
    }
}

fn line(r: &mut impl BufRead, limit: usize) -> R<Vec<u8>> {
    let mut data = Vec::new();
    r.take(limit as u64 + 1)
        .read_until(b'\n', &mut data)
        .map_err(|_| BAD)?;
    if data.len() > limit || data.last() != Some(&b'\n') {
        return Err(BAD);
    }
    Ok(data)
}

pub(in crate::cutover) fn item(r: &mut impl BufRead, limit: usize) -> R<Value> {
    let mut bytes = line(r, limit)?;
    bytes.pop();
    let v: Value = serde_json::from_slice(&bytes).map_err(|_| BAD)?;
    if serde_json::to_vec(&v).map_err(|_| BAD)? != bytes {
        return Err(BAD);
    }
    Ok(v)
}

fn binary(v: &Value, n: usize) -> R<Vec<u8>> {
    let len = n.div_ceil(3) * 4;
    let b = decoded(v.as_str().ok_or(BAD)?, len..=len)?;
    if b.len() != n {
        return Err(BAD);
    }
    Ok(b)
}

fn roster(v: &Value, s: &Value, slot: usize, purpose: &str) -> R<Vec<Vec<u8>>> {
    if v.as_object().map(|x| x.len()) != Some(TRUST.len())
        || v["version"] != SUITE
        || v["algorithm"] != "ML-DSA-87"
        || v["chain"] != s[1]
        || v["genesis"] != s[2]
        || v["policy"] != s[3]
        || v["purpose"] != purpose
        || v["start"] != 2
        || v["end"].as_u64().is_none_or(|end| end < 3)
    {
        return Err(BAD);
    }
    let raw = serde_json::to_vec(&Ordered(v)).map_err(|_| BAD)?;
    if s[11][slot] != hex::encode(Sha256::digest(raw)) {
        return Err(BAD);
    }
    v["keys"]
        .as_array()
        .ok_or(BAD)?
        .iter()
        .map(|v| binary(v, 2592))
        .collect()
}

fn proofs(rows: &[Value], count: usize) -> R<Vec<(usize, Vec<u8>)>> {
    let mut mask = 0u64;
    rows.iter()
        .map(|v| {
            let [index, sig] = v.as_array().ok_or(BAD)?.as_slice() else {
                return Err(BAD);
            };
            let idx = index.as_u64().filter(|&x| x < count as u64).ok_or(BAD)?;
            if mask & (1 << idx) != 0 {
                return Err(BAD);
            }
            mask |= 1 << idx;
            Ok((idx as usize, binary(sig, 4627)?))
        })
        .collect()
}

struct Header {
    statement: Value,
    envelope: Value,
    report: Value,
}

fn header(
    pins: &[String],
    retained: &str,
    input: &mut impl BufRead,
    time: Option<[u64; 2]>,
    opening: Option<&Value>,
) -> R<Header> {
    if pins.len() != 6 || pins.iter().any(|x| x.len() != 64) || retained.len() != 64 {
        return Err(BAD);
    }
    let statement = item(&mut *input, CAPS[0])?;
    let wire = String::from_utf8(line(&mut *input, CAPS[1])?).map_err(|_| BAD)?;
    let envelope: Value = serde_json::from_str(&wire).map_err(|_| BAD)?;
    let report = item(&mut *input, CAPS[2])?;
    if field(&report, "challenge_sha256")? != retained {
        return Err(BAD);
    }
    let (now, elapsed) = time.map_or_else(
        || (report["checked_at"].clone(), json!(0)),
        |[now, elapsed]| (json!(now), json!(elapsed)),
    );
    let args = [
        json!(pins),
        envelope["challenge"].clone(),
        now,
        elapsed,
        statement,
        Value::String(wire),
        report,
    ];
    let status = review(&args)?;
    if time.is_some() && status["within_window"] != true {
        return Err(BAD);
    }
    let [_, _, _, _, statement, _, report] = args;
    if let Some(expected) = opening
        && (time.is_none()
            || statement[11][0] != opening::RETIRING
            || &report["opening"] != expected)
    {
        return Err(BAD);
    }
    Ok(Header {
        statement,
        envelope,
        report,
    })
}

fn live(
    input: &mut impl BufRead,
    h: &Header,
    keys: Vec<Vec<u8>>,
    threshold: u64,
    i: usize,
) -> R<CustodyMessage> {
    let slot = INDEX[i];
    let signatures = item(input, CAPS[4])?;
    let rows = signatures.as_array().ok_or(BAD)?;
    let n = keys.len();
    let counts = [
        i as u64,
        threshold,
        n as u64,
        rows.len() as u64,
        if slot == 15 {
            0
        } else {
            h.report["archived"][slot].as_u64().ok_or(BAD)?
        },
        h.report["signature_counts"][i].as_u64().ok_or(BAD)?,
    ];
    if quorum(&counts)? != 1 {
        return Err(BAD);
    }
    Ok(CustodyMessage {
        keys,
        signatures: proofs(rows, n)?,
        message: decoded(
            h.envelope["messages"][i][1].as_str().ok_or(BAD)?,
            4..=prompt::LIMIT,
        )?,
    })
}

fn read(
    pins: &[String],
    retained: &str,
    mut input: impl BufRead,
    time: Option<[u64; 2]>,
    bound: Option<&Value>,
) -> R<(Vec<CustodyMessage>, [CustodyMessage; 7])> {
    let h = header(pins, retained, &mut input, time, bound)?;
    let mut seen = BTreeSet::new();
    let mut prior = Vec::new();
    let mut out: Vec<CustodyMessage> = Vec::with_capacity(LIVE.len());
    for slot in 1..=15 {
        let index = INDEX.iter().position(|&x| x == slot);
        if time.is_none() && index.is_none() {
            continue;
        }
        let v = item(&mut input, CAPS[3])?;
        let n = v["keys"].as_array().ok_or(BAD)?.len();
        if !(1..=64).contains(&n) {
            return Err(BAD);
        }
        let threshold = v["threshold"].as_u64().ok_or(BAD)?;
        let purpose = match slot {
            1..=3 => "update",
            4..=12 => h.statement[10][slot].as_str().ok_or(BAD)?,
            13 | 14 => "transfer",
            15 => "checkpoint",
            _ => return Err(BAD),
        };
        let keys = roster(&v, &h.statement, slot, purpose)?;
        if matches!(slot, 5 | 9) {
            if keys != out.first().ok_or(BAD)?.keys {
                return Err(BAD);
            }
        } else if keys
            .iter()
            .any(|b| b.iter().all(|x| *x == 0) || !seen.insert(Sha256::digest(b)))
        {
            return Err(BAD);
        }
        if time.is_some() && slot < 15 {
            let saved = appointments::message(&mut input, &h, slot, purpose, threshold, keys)?;
            if let Some(i) = index {
                out.push(live(&mut input, &h, saved.keys.clone(), threshold, i)?);
            }
            prior.push(saved);
        } else {
            out.push(live(&mut input, &h, keys, threshold, index.ok_or(BAD)?)?);
        }
    }
    if !input.fill_buf().map_err(|_| BAD)?.is_empty() {
        return Err(BAD);
    }
    Ok((prior, out.try_into().map_err(|_| BAD)?))
}

pub fn custody_messages(
    pins: &[String],
    retained: &str,
    input: impl BufRead,
) -> R<[CustodyMessage; 7]> {
    Ok(read(pins, retained, input, None, None)?.1)
}

pub fn custody_appointments(
    pins: &[String],
    retained: &str,
    at: [u64; 2],
    input: impl BufRead,
) -> R<([CustodyMessage; 14], [CustodyMessage; 7])> {
    let (prior, live) = read(pins, retained, input, Some(at), None)?;
    Ok((prior.try_into().map_err(|_| BAD)?, live))
}
