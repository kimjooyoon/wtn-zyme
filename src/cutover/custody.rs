use super::{BAD, HEAD, REVISION, SECONDS, SUITE, counts, distinct, hexword};
use crate::{R, Value, checkpoint::observe, json, library::hash};
use serde::{Serialize, Serializer, ser::SerializeStruct};
use sha2::{Digest, Sha256};

pub(crate) mod evidence;
mod prompt;

const ID: &str = "wtn.native.pq-custody.1";
const CONTRACT: &str = "de15e3714eff1d2d67a3c3d4772ba3ac6502e2216e98eb9e41472450342cb660";
const PREVIOUS: &str = "f0bf4d2f95f1a578155a49b3f2fa9047bd7ee67a0ab656a284ecdb0aa37c0e16";
const LIVE: [&str; 7] = [
    "prepare",
    "vote",
    "receipt",
    "checkpoint",
    "founder_possession",
    "pool_possession",
    "external_latest",
];
const INDEX: [usize; 7] = [4, 5, 8, 9, 13, 14, 15];
const HALF: u64 = 5_000_000_000_000;

struct Balance(u64);
impl Serialize for Balance {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut p = s.serialize_struct("Purse", 2)?;
        p.serialize_field("free", &0u64)?;
        p.serialize_field("earned", &self.0)?;
        p.end()
    }
}

struct Opening<'a>(&'a str, &'a str);
impl Serialize for Opening<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut p = s.serialize_struct("Opening", 5)?;
        p.serialize_field("events", self.0)?;
        p.serialize_field("checkpoint", self.1)?;
        p.serialize_field("issued", &Balance(HALF * 2))?;
        p.serialize_field("founder", &Balance(HALF))?;
        p.serialize_field("rewards", &Balance(HALF))?;
        p.end()
    }
}

fn decoded(text: &str, lengths: std::ops::RangeInclusive<usize>) -> R<Vec<u8>> {
    if !lengths.contains(&text.len()) || !text.len().is_multiple_of(4) {
        return Err(BAD);
    }
    let core = text.trim_end_matches('=');
    if text.len() - core.len() > 2 {
        return Err(BAD);
    }
    let mut raw = Vec::with_capacity(text.len() / 4 * 3);
    let (mut buffer, mut bits) = (0u16, 0u8);
    for b in core.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err(BAD),
        };
        buffer = (buffer << 6) | u16::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            raw.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    if buffer != 0 {
        return Err(BAD);
    }
    Ok(raw)
}

fn field<'a>(v: &'a Value, key: &str) -> R<&'a str> {
    v[key].as_str().filter(|x| hexword(x)).ok_or(BAD)
}

struct Request<'a> {
    opening: Opening<'a>,
    opened: u64,
    expires: u64,
    digest: String,
}

fn review(input: &[Value]) -> R<Value> {
    let [pins, challenge, now, elapsed, rest @ ..] = input else {
        return Err(BAD);
    };
    let (now, elapsed) = (now.as_u64().ok_or(BAD)?, elapsed.as_u64().ok_or(BAD)?);
    if !distinct(pins, 6) {
        return Err(BAD);
    }
    let missing = || json!({"result":"unknown","reason":"missing_receipt","next":"fresh_read"});
    if matches!(rest,[report] if report.is_null()) {
        return Ok(missing());
    }
    let challenge = challenge.as_str().ok_or(BAD)?;
    let raw = decoded(challenge, 1024..=1280)?;
    let q: Value = serde_json::from_slice(&raw).map_err(|_| BAD)?;
    let opened = q[7].as_u64().ok_or(BAD)?;
    let expires = opened.checked_add(SECONDS).ok_or(BAD)?;
    let nonce = q[6].as_str().filter(|x| hexword(x)).ok_or(BAD)?;
    let opening = Opening(field(&q[5], "events")?, field(&q[5], "checkpoint")?);
    let expected = serde_json::to_vec(&(
        ID,
        "read_only",
        pins,
        1,
        HEAD,
        &opening,
        nonce,
        opened,
        expires,
    ))
    .map_err(|_| BAD)?;
    if raw != expected {
        return Err(BAD);
    }
    let req = Request {
        opening,
        opened,
        expires,
        digest: hex::encode(Sha256::digest(&raw)),
    };
    match rest {
        [report] => receipt(pins, now, elapsed, report, req),
        [statement, wire, tail @ ..] if tail.len() <= 1 => {
            prompt::check(pins, statement, challenge, &req.digest, wire)?;
            let mut view = match tail {
                [] => {
                    let within = observe(&[opened, opened, expires, now, elapsed])? == 1;
                    json!({"basis":"request_bytes_only","within_window":within,
                        "next":if within {"independent_policy_review"} else {"fresh_read"}})
                }
                [report] if report.is_null() => missing(),
                [report] => receipt(pins, now, elapsed, report, req)?,
                _ => return Err(BAD),
            };
            view["matched_requests"] = json!(LIVE.len());
            Ok(view)
        }
        _ => Err(BAD),
    }
}

fn receipt(pins: &Value, now: u64, elapsed: u64, report: &Value, req: Request<'_>) -> R<Value> {
    let Request {
        opening,
        opened,
        expires,
        digest,
    } = req;
    let checked = report["checked_at"].as_u64().ok_or(BAD)?;
    if observe(&[opened, opened, expires, checked, 0])? != 1 {
        return Err(BAD);
    }
    let archive = counts(&report["archived"], 0..15)?;
    let live = counts(&report["signature_counts"], INDEX)?;
    for (i, k) in INDEX.into_iter().enumerate().take(6) {
        if live[i].as_u64().ok_or(BAD)? > archive[k].as_u64().ok_or(BAD)? {
            return Err((27, i));
        }
    }
    let expected = json!({"id":ID,"suite":SUITE,"scope":"pinned_opening_only","height":1,"head":HEAD,
       "candidate":pins,"opening":opening,"ledger_replayed":true,"genesis_signatures":3,
       "archived":archive,"live_roles":LIVE,"signature_counts":live,
       "challenge_sha256":digest,"checked_at":checked,"expires_at":expires,
       "operator_model":"single","independent_control":null,"current":null,"canonical_claims":null,
       "distributable":null,"recipient_net":null,"issuer_authorized":null,"external_pins_authenticated":null,
       "balance_delta":0,"mint":0,"chain_write":false,"local_write":false,"activation":false,"authority":[],
       "approved":false,"ready":false,"sign":false,"retry":false});
    if *report != expected {
        return Err(BAD);
    }
    let within = observe(&[opened, checked, expires, now, elapsed])? == 1;
    let (next, reason) = if within {
        ("independent_checkpoint_review", "opening_only")
    } else if now < checked {
        ("fresh_read", "clock_order")
    } else {
        ("fresh_read", "expired")
    };
    Ok(json!({"basis":"reported_fields_only","within_window":within,"reason":reason,"next":next}))
}

pub(super) fn inspect(v: &Value) -> R<Value> {
    let mut out = match v.as_u64() {
        Some(0) => {
            json!({"wtn":REVISION,"argv":["wtn-asset","pq"],"pointer":"/transition/floor/custody","id":ID,"sha256":CONTRACT,"hold_exit":2})
        }
        Some(1) => {
            json!({"input":["independent_pins[6]","retained_prompt.challenge","now_s","elapsed_s","reply|null"],
            "suite":SUITE,"ttl_s":SECONDS,"requires":"retained_v1_only","v2":"pq_succession","trust":"external","checks":"report_only"})
        }
        Some(2) => prompt::contract(),
        Some(3) => evidence::discovery(),
        Some(4) => evidence::extended_hint(),
        Some(5) => evidence::opening::hint(),
        None if v.is_object() && v["id"] == ID => match hash(v).as_str() {
            CONTRACT => {
                json!({"argv":v["argv"],"hold_exit":2,"next":"external_pin_review","use_candidate_as_pin":false,
                "native_argv":v["opening_only"]["argv"],"bind":[17,88,2]})
            }
            PREVIOUS => {
                json!({"historical":true,"next":"refresh_profile","use_candidate_as_pin":false})
            }
            _ => evidence::opening::preview(v)?,
        },
        None => review(v.as_array().ok_or(BAD)?)?,
        _ => return Err(BAD),
    };
    out["verified"] = json!(false);
    out["activation"] = json!(false);
    out["write"] = json!(false);
    Ok(out)
}
