use super::{
    BAD, Digest, INDEX, LIVE, R, REVISION, SUITE, Serialize, SerializeStruct, Serializer, Sha256,
    Value, decoded, field, json, prompt, review,
};
use crate::checkpoint::{QUORUM, quorum};
use std::{
    collections::BTreeSet,
    io::{BufRead, Read},
};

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
    json!({"source":[17,88],"suite":SUITE,"checks":"seven_pinned_messages_only"})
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

fn item(r: &mut impl BufRead, limit: usize) -> R<Value> {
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

fn roster(v: &Value, s: &Value, i: usize) -> R<Vec<Vec<u8>>> {
    if v.as_object().map(|x| x.len()) != Some(TRUST.len())
        || v["version"] != SUITE
        || v["algorithm"] != "ML-DSA-87"
        || v["chain"] != s[1]
        || v["genesis"] != s[2]
        || v["policy"] != s[3]
        || v["purpose"] != prompt::purpose(i)
        || v["start"] != 2
        || v["end"].as_u64().is_none_or(|end| end < 3)
    {
        return Err(BAD);
    }
    let raw = serde_json::to_vec(&Ordered(v)).map_err(|_| BAD)?;
    if s[11][INDEX[i]] != hex::encode(Sha256::digest(raw)) {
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

pub fn custody_messages(
    pins: &[String],
    retained: &str,
    mut input: impl BufRead,
) -> R<[CustodyMessage; 7]> {
    if pins.len() != 6 || pins.iter().any(|x| x.len() != 64) || retained.len() != 64 {
        return Err(BAD);
    }
    let statement = item(&mut input, CAPS[0])?;
    let wire = String::from_utf8(line(&mut input, CAPS[1])?).map_err(|_| BAD)?;
    let envelope: Value = serde_json::from_str(&wire).map_err(|_| BAD)?;
    let report = item(&mut input, CAPS[2])?;
    if field(&report, "challenge_sha256")? != retained {
        return Err(BAD);
    }
    let args = [
        json!(pins),
        envelope["challenge"].clone(),
        report["checked_at"].clone(),
        json!(0),
        statement,
        Value::String(wire),
        report,
    ];
    review(&args)?;
    let (s, r) = (&args[4], &args[6]);
    let mut seen = BTreeSet::new();
    let mut out: Vec<CustodyMessage> = Vec::with_capacity(LIVE.len());
    for (i, slot) in INDEX.into_iter().enumerate() {
        let v = item(&mut input, CAPS[3])?;
        let signatures = item(&mut input, CAPS[4])?;
        let rows = signatures.as_array().ok_or(BAD)?;
        let n = v["keys"].as_array().ok_or(BAD)?.len();
        let archived = if slot == 15 {
            0
        } else {
            r["archived"][slot].as_u64().ok_or(BAD)?
        };
        let counts = [
            i as u64,
            v["threshold"].as_u64().ok_or(BAD)?,
            n as u64,
            rows.len() as u64,
            archived,
            r["signature_counts"][i].as_u64().ok_or(BAD)?,
        ];
        if quorum(&counts)? != 1 {
            return Err(BAD);
        }
        let keys = roster(&v, s, i)?;
        if matches!(slot, 5 | 9) {
            if keys != out[0].keys {
                return Err(BAD);
            }
        } else if keys
            .iter()
            .any(|b| b.iter().all(|x| *x == 0) || !seen.insert(Sha256::digest(b)))
        {
            return Err(BAD);
        }
        let signatures = proofs(rows, n)?;
        let message = decoded(
            envelope["messages"][i][1].as_str().ok_or(BAD)?,
            4..=prompt::LIMIT,
        )?;
        out.push(CustodyMessage {
            keys,
            signatures,
            message,
        });
    }
    if !input.fill_buf().map_err(|_| BAD)?.is_empty() {
        return Err(BAD);
    }
    out.try_into().map_err(|_| BAD)
}
