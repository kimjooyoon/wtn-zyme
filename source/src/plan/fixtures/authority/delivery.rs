use super::{Probe, READERS, Task, Value, json, sha};

mod controls;

const BIND: Task = Task(
    "wtn-zyme#delivery_octets.order_request_binding",
    "body_bind",
);
const DECODE: Task = Task(
    "wtn-zyme#delivery_octets.fragment_hex_decoder",
    "body_decode",
);
const COMPARE: Task = Task(
    "wtn-zyme#delivery_octets.approved_body_comparison",
    "body_compare",
);
const REVIEW: Task = Task(
    "wtn-zyme#delivery_octets.content_review_router",
    "body_review",
);
const CHANGES: Task = Task(
    "wtn-zyme#delivery_octets.approval_mismatch_locator",
    "body_changes",
);
const ROUTE: Task = Task(
    "wtn-zyme#delivery_octets.least_cost_body_route",
    "body_route",
);

const MCP: [&str; 2] = ["2025-11-25", "2026-07-28"];
const METHODS: [&str; 3] = ["read", "reads", "claims"];

fn identity(bytes: &[u8]) -> Value {
    json!([bytes.len(), sha(bytes)])
}

fn original(bytes: &[u8]) -> Value {
    match std::str::from_utf8(bytes) {
        Ok(s) => json!(["original", s]),
        Err(_) => json!(["original",{"hex":hex::encode(bytes)}]),
    }
}

fn plan(protocol: &str, method: &str) -> Value {
    let mut v = json!({"method":method,"arguments":{"original":true}});
    if method == "claims" {
        v["arguments"]["include_text"] = json!(true);
    }
    if protocol == MCP[0] {
        v["initialize"] = json!({"protocolVersion":protocol});
    } else {
        v["_meta"] = json!({
            "io.modelcontextprotocol/protocolVersion":protocol,
            "io.modelcontextprotocol/clientCapabilities":{}
        });
    }
    v
}

fn vectors(index: usize) -> Vec<Vec<u8>> {
    let patterns: [&[u8]; 14] = [
        b"\xff",
        b"ff",
        b"6666",
        b"\0",
        b"\n",
        b"\"",
        b"\\",
        b"\r\n",
        b"\x80",
        b"\xc0\x80",
        "한".as_bytes(),
        "\u{fffd}".as_bytes(),
        b"\t\\\"\0",
        b"wtn-z1:raw",
    ];
    let mut bodies: Vec<_> = patterns.iter().map(|x| x.repeat(index + 1)).collect();
    let boundary = (4096usize >> (index % 8)) - index / 8;
    bodies.push(vec![0; boundary - 1]);
    bodies.push(vec![255; boundary]);
    bodies
}

struct Sample<'a> {
    protocol: &'a str,
    method: &'a str,
    visible: bool,
    source: Value,
    offset: usize,
    bytes: &'a [u8],
}

impl Sample<'_> {
    fn bind(&self, cases: &mut Vec<Probe>) {
        let pin = &self.source[0];
        let id = &self.source[1];
        let tool = if self.method == "claims" {
            "claims"
        } else {
            "reads"
        };
        let mut want = plan(self.protocol, tool);
        want["arguments"]["revision"] = pin.clone();
        let host = json!([[id, self.offset], ["other", 9]]);
        let wanted = if self.method == "read" {
            want["arguments"]["ids"] = json!([id]);
            json!([self.source])
        } else {
            want["arguments"]["ids"] = json!(["other", id]);
            json!([[pin, "other", 9], self.source])
        };
        BIND.add(
            cases,
            json!([[self.protocol, true], tool, pin, host, wanted]),
            want,
        );
    }

    fn decode(&self, cases: &mut Vec<Probe>) {
        let n = self.bytes.len();
        let hex = hex::encode(self.bytes);
        let id = self.offset + 1;
        let parts = if n <= 64 {
            let digits: Vec<_> = hex.char_indices().map(|(i, c)| json!([id, i, c])).collect();
            Value::Array(digits)
        } else {
            let end = hex.len() - 1;
            json!([
                [id, 0, &hex[..1]],
                [id, 1, &hex[1..end]],
                [id, end, &hex[end..]]
            ])
        };
        let text = std::str::from_utf8(self.bytes).ok();
        let body = json!([self.bytes, n, text.is_some()]);
        DECODE.add(
            cases,
            json!([self.source, id, n, parts]),
            json!([self.source, self.offset + n, body, sha(self.bytes)]),
        );
        let (kind, review) = match (self.method, text) {
            ("read", None) => ("text", json!({"hold":"invalid_utf8"})),
            ("read", Some(s)) => ("text", json!(["text", s])),
            ("reads", Some(s)) => ("auto", json!(["text", s])),
            ("reads", None) => ("auto", json!(["digest", sha(self.bytes)])),
            _ => ("digest", json!(["digest", sha(self.bytes)])),
        };
        REVIEW.add(cases, json!([body, kind]), review);
    }

    fn candidate(&self, tool: &str) -> Value {
        let reply = if self.visible {
            original(self.bytes)
        } else {
            let label = if tool == "read" {
                "refusal"
            } else {
                "withheld"
            };
            json!(["original",{(label):"not_paid","bytes":self.bytes.len(),"sha256":sha(self.bytes)}])
        };
        let wire = match tool {
            "read" if !self.visible => reply[1].clone(),
            "read" => json!({"value":reply[1]}),
            "reads" => json!({"items":[reply[1]]}),
            _ => json!({"items":[{"claim":self.source[1],"phase":"paid","text":reply[1]}]}),
        };
        json!([tool, wire.to_string().len(), reply])
    }

    fn compare(&self, cases: &mut Vec<Probe>, reply: &Value) {
        let received = identity(self.bytes);
        let mut approved = hex::encode(self.bytes);
        let mut observed = reply.clone();
        let want = if !self.visible {
            json!([self.source, "withheld"])
        } else if self.bytes == b"\xff" {
            approved = "6666".into();
            json!([self.source, "different", received])
        } else if self.bytes == b"ff" {
            approved = "ff".into();
            json!([self.source, "different", received])
        } else if self.bytes == b"6666" {
            approved = "ff".into();
            observed = json!(["display", "ff"]);
            json!([self.source, "original_read_needed"])
        } else {
            json!([self.source, "equal", received])
        };
        COMPARE.add(cases, json!([self.source, approved, observed]), want);
    }

    fn locate(&self, cases: &mut Vec<Probe>, reply: &Value) {
        let last = self.bytes.len() - 1;
        let mut chunks = Vec::new();
        if last > 0 {
            chunks.push(identity(&self.bytes[..last]));
        }
        let changed = self.method == "reads";
        chunks.push(identity(&[self.bytes[last] ^ u8::from(changed)]));
        let mut want = json!({"mismatches":[],"unresolved":[]});
        if !self.visible {
            want["unresolved"] = json!([self.source[1]]);
        } else if changed {
            let at = self.offset + last;
            want["mismatches"] = json!([[self.source[1], at, at + 1]]);
        }
        CHANGES.add(
            cases,
            json!([[[self.source, chunks]], [[self.source, reply]]]),
            want,
        );
    }

    fn route(&self, cases: &mut Vec<Probe>, index: usize) {
        let mut routes = METHODS.map(|tool| self.candidate(tool));
        let chosen = &routes[index];
        self.compare(cases, &chosen[2]);
        self.locate(cases, &chosen[2]);
        let need = if self.method == "claims" {
            "claim_body"
        } else {
            "body"
        };
        let pin = (self.method == "reads").then_some(&self.source[0]);
        let want = if self.visible {
            let mut plan = plan(self.protocol, self.method);
            if let Some(rev) = pin {
                plan["arguments"]["revision"] = rev.clone();
            }
            plan["bytes"] = chosen[1].clone();
            plan
        } else {
            json!({"hold":"missing_scope"})
        };
        routes.reverse();
        let args = json!([
            [self.protocol, true],
            need,
            self.visible,
            identity(self.bytes),
            pin,
            routes
        ]);
        ROUTE.add(cases, args, want);
    }
}

pub(super) fn add(cases: &mut Vec<Probe>) {
    controls::add(cases);
    for (p, protocol) in MCP.into_iter().enumerate() {
        for (m, method) in METHODS.into_iter().enumerate() {
            for (r, (actor, visible)) in READERS.into_iter().enumerate() {
                let index = 12 * p + 4 * m + r;
                let pin = sha(format!("{protocol}/{method}/{actor}").as_bytes());
                for (v, bytes) in vectors(index).iter().enumerate() {
                    let offset = 100 + 4096 * v;
                    let sample = Sample {
                        protocol,
                        method,
                        visible,
                        source: json!([pin, (v + 1).to_string(), offset]),
                        offset,
                        bytes,
                    };
                    sample.bind(cases);
                    sample.decode(cases);
                    sample.route(cases, m);
                }
            }
        }
    }
}
