use crate::{R, Value, json, tranche::Step};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

mod body;
mod orders;
pub(crate) mod payouts;
mod route;

const LIMIT: usize = 4096;
const PEER: &str = "peer:[mcp_date,original_bool]";
const NEED: &str = "need:body|claim_body";
const SOURCE: &str = "source:[revision,id,offset]";
const REPLY: &str = "reply:[original,utf8|{hex}|denial]|[display,text|denial]";
const ASSEMBLED: &str = "[source,end,[octets,size,is_utf8],sha256]|hold";

#[rustfmt::skip]
pub(crate) const STEPS: &[Step] = &[
    Step {
        id: 800, key: "delivery_octets.reply_mode_negotiation", name: "body_mode",
        fields: &[PEER, "method:read|reads|claims", NEED],
        tags: "body_mode MCP 2025-11-25 2026-07-28 lossless original include_text",
        out: "initialize|_meta method arguments|hold", after: None,
    },
    Step {
        id: 801, key: "delivery_octets.order_request_binding", name: "body_bind",
        fields: &[PEER, "method:reads|claims", "host_revision", "approved:[id,offset]*", "want:[revision,id,offset]*"],
        tags: "body_bind approved order ids revision original offset",
        out: "pinned arguments|hold", after: Some(800),
    },
    Step {
        id: 802, key: "delivery_octets.fragment_hex_decoder", name: "body_decode",
        fields: &[SOURCE, "reply_id", "size:1..4096", "fragments:[reply_id,nibble,lower_hex]*"],
        tags: "body_decode hex fragment nibble resume original bytes extent",
        out: ASSEMBLED, after: Some(801),
    },
    Step {
        id: 803, key: "delivery_octets.approved_body_comparison", name: "body_compare",
        fields: &[SOURCE, "approved_lower_hex", REPLY],
        tags: "body_compare approved original utf8 hex display withheld",
        out: "[source,equal|different,[size,sha256]]|[source,original_read_needed|withheld]", after: Some(800),
    },
    Step {
        id: 804, key: "delivery_octets.content_review_router", name: "body_review",
        fields: &["[octets,size,is_utf8]", "kind:auto|text|digest"],
        tags: "body_review binary valid utf8 digest text",
        out: "[digest,sha256]|[text,utf8]|hold", after: Some(802),
    },
    Step {
        id: 805, key: "delivery_octets.approval_mismatch_locator", name: "body_changes",
        fields: &["approved:[source,[[size,sha256]...]]*", "received:[source,reply]*"],
        tags: "body_changes approved chunk digest first mismatch extent",
        out: "mismatches:[id,start,end]* unresolved:ids", after: Some(802),
    },
    Step {
        id: 806, key: "delivery_octets.bounded_body_assembly", name: "body_assemble",
        fields: &[SOURCE, "size:1..4096", "slices:[byte,lower_hex]*"],
        tags: "body_assemble ordered slices byte length limit 4096",
        out: ASSEMBLED, after: Some(802),
    },
    Step {
        id: 807, key: "delivery_octets.denied_body_diagnostics", name: "body_denials",
        fields: &["expected:[id,[size,sha256]]*", "denied:[id,refusal|withheld]*"],
        tags: "body_denials redacted mismatch withheld access missing scope",
        out: "reasons:[mismatch|missing_scope]* requests:[]", after: Some(801),
    },
    Step {
        id: 808, key: "delivery_octets.claim_body_join", name: "body_claims",
        fields: &["body_compare[]", "include_text:bool", "claims:[source,phase,[size,sha256],visible,reply_or_null?]*"],
        tags: "body_claims join verified reads include_text unresolved",
        out: "reusable:[id,phase,[size,sha256]]* unresolved:ids", after: Some(803),
    },
    Step {
        id: 809, key: "delivery_octets.least_cost_body_route", name: "body_route",
        fields: &[PEER, NEED, "host_visible:bool", "[size,sha256]", "revision|null", "routes:[method,cost_bytes,reply|null]*"],
        tags: "body_route cheapest lossless read reads claims visible original",
        out: "initialize|_meta method arguments bytes|hold ties:read,reads,claims", after: Some(808),
    },
];

pub(crate) fn run(name: &str, params: &[&Value]) -> R<Value> {
    match (name, params) {
        ("body_mode", [peer, method, need]) => route::mode(peer, method, need),
        ("body_bind", [peer, method, pin, host, want]) => {
            route::bind(peer, method, pin, host, want)
        }
        ("body_decode", [source, reply, size, parts]) => {
            body::assemble(source, Some(reply), size, parts)
        }
        ("body_compare", [source, approved, reply]) => body::compare(source, approved, reply),
        ("body_review", [bytes, kind]) => body::review(bytes, kind),
        ("body_changes", [approved, received]) => orders::changes(approved, received),
        ("body_assemble", [source, size, parts]) => body::assemble(source, None, size, parts),
        ("body_denials", [expected, denied]) => orders::denials(expected, denied),
        ("body_claims", [reads, include, claims]) => orders::join(reads, include, claims),
        ("body_route", [peer, need, visible, want, pin, routes]) => {
            route::choose(peer, need, visible, want, pin, routes)
        }
        _ => None,
    }
    .ok_or((27, 0))
}

fn hold(reason: &str) -> Value {
    json!({"hold":reason})
}

fn row<const N: usize>(v: &Value) -> Option<&[Value; N]> {
    v.as_array()?.as_slice().try_into().ok()
}

fn rows(v: &Value, min: usize, max: usize) -> Option<&[Value]> {
    let a = v.as_array()?;
    (min..=max).contains(&a.len()).then_some(a)
}

fn number(v: &Value) -> Option<usize> {
    v.as_u64()
        .filter(|n| *n <= 1_000_000_000)
        .map(|n| n as usize)
}

fn id(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| {
        (1..=500).contains(&s.len())
            && !s.contains(['#', '"'])
            && !s.chars().any(|c| c.is_whitespace() || c.is_control())
    })
}

fn nibble(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    }
}

fn fingerprint(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| nibble(b).is_some())
}

fn revision(v: &Value) -> Option<&str> {
    let s = v.as_str()?;
    fingerprint(s.strip_prefix("snapshot-").unwrap_or(s)).then_some(s)
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Source<'a> {
    pin: &'a str,
    id: &'a str,
    offset: u64,
}

impl<'a> Source<'a> {
    fn parse(v: &'a Value) -> Option<Self> {
        let [pin, name, offset] = row(v)?;
        Some(Self {
            pin: revision(pin)?,
            id: id(name)?,
            offset: offset.as_u64()?,
        })
    }

    fn at(self, n: usize) -> Option<u64> {
        self.offset.checked_add(n as u64)
    }
}

fn digest(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

#[derive(PartialEq, Eq)]
struct Identity<'a> {
    size: usize,
    hash: &'a str,
}

impl<'a> Identity<'a> {
    fn new(size: &Value, hash: &'a Value) -> Option<Self> {
        let size = number(size)?;
        let hash = hash.as_str()?;
        ((1..=LIMIT).contains(&size) && fingerprint(hash)).then_some(Self { size, hash })
    }

    fn parse(v: &'a Value) -> Option<Self> {
        let [size, hash] = row(v)?;
        Self::new(size, hash)
    }

    fn matches(&self, bytes: &[u8]) -> bool {
        self.size == bytes.len() && self.hash == digest(bytes)
    }
}
