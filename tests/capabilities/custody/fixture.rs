use serde_json::{Value, json};
use sha2::{Digest, Sha256};
pub(crate) const HEAD: &str = "992cd0ed74b4a320d92f130d4d990ed7cd7094d71d6203f95571b5c630b93c83";
pub(crate) const ID: &str = "wtn.native.pq-custody.1";
pub(crate) fn encode(raw: impl AsRef<[u8]>) -> Value {
    const CHARSET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut data = String::new();
    for c in raw.as_ref().chunks(3) {
        let mut q = [0u8; 4];
        q[1..=c.len()].copy_from_slice(c);
        let n = u32::from_be_bytes(q);
        for i in 0..4 {
            data.push(if i > c.len() {
                '='
            } else {
                CHARSET[((n >> (18 - 6 * i)) & 63) as usize] as char
            });
        }
    }
    json!(data)
}

pub(crate) fn sample(start: u64) -> (Value, String) {
    let pins: Vec<_> = (1..=6).map(|i| format!("{i:064x}")).collect();
    let (events, root, nonce) = ("a".repeat(64), "b".repeat(64), "c".repeat(64));
    let end = start + 90;
    let opening = format!(
        r#"{{"events":"{events}","checkpoint":"{root}","issued":{{"free":0,"earned":10000000000000}},"founder":{{"free":0,"earned":5000000000000}},"rewards":{{"free":0,"earned":5000000000000}}}}"#
    );
    let statement = format!(
        r#"["{ID}","read_only",{},1,"{HEAD}",{opening},"{nonce}",{start},{end}]"#,
        json!(pins)
    );
    let v = json!({"id":ID,"suite":"wtn.native.ml-dsa-87.1","scope":"pinned_opening_only","height":1,"head":HEAD,
        "candidate":pins,"opening":serde_json::from_str::<Value>(&opening).unwrap(),
        "genesis_signatures":3,"ledger_replayed":true,"archived":[3,1,1,1,3,3,1,1,1,3,4,1,1,1,1],
        "live_roles":["prepare","vote","receipt","checkpoint","founder_possession","pool_possession","external_latest"],
        "signature_counts":[3,3,1,3,1,1,3],"challenge_sha256":hex::encode(Sha256::digest(statement.as_bytes())),
        "checked_at":start+1,"expires_at":end,"operator_model":"single","independent_control":null,
        "current":null,"canonical_claims":null,"distributable":null,"recipient_net":null,"issuer_authorized":null,
        "external_pins_authenticated":null,"balance_delta":0,"mint":0,"chain_write":false,"local_write":false,
        "activation":false,"authority":[],"approved":false,"ready":false,"sign":false,"retry":false});
    (
        json!([pins, encode(&statement), start + 2, 2, v]),
        statement,
    )
}

pub(crate) fn digest(v: &Value) -> String {
    hex::encode(Sha256::digest(serde_json::to_vec(v).unwrap()))
}

pub(crate) fn plan() -> Value {
    let roots: Vec<_> = (1..=16).map(|i| format!("{i:064x}")).collect();
    let image = format!("{:064x}", 99);
    let mut statement = json!([
        "wtn.native.pq-handover.1",
        "wtn-mainnet",
        "1aa5504554746d840928f69ec71ee82fd7da2f4f4f79c593a1cfe35793113051",
        "9cd3bc10cabe678879439dd90c8a12b79a03222360ce56c9f043ceab2b64b2e4",
        "992cd0ed74b4a320d92f130d4d990ed7cd7094d71d6203f95571b5c630b93c83",
        "82bb2230273381ef7c2c2a4406c0ce0a2d04f7e095a3585c9884cccfe1c835d9",
        "wtn.native.ml-dsa-87.1",
        [
            "key_only",
            1,
            0,
            10000000000000u64,
            ["founder", "ecosystem_agent_rewards"],
            [5000000000000u64, 5000000000000u64]
        ],
        [
            "first_appointments",
            [
                "transfer", "credit", "receipt", "recovery", "release", "update"
            ]
        ]
    ]);
    statement.as_array_mut().unwrap().extend([
        json!(image),
        json!([
            "retire_validators",
            "original_policy",
            "founder_consent",
            "pool_consent",
            "prepare",
            "vote",
            "transfer",
            "credit",
            "receipt",
            "checkpoint",
            "recovery",
            "release",
            "update",
            "founder_possession",
            "pool_possession",
            "external_latest"
        ]),
        json!(roots),
    ]);
    let pins = json!([
        roots[1],
        roots[2],
        roots[3],
        roots[15],
        image,
        digest(&statement)
    ]);
    json!({"id":statement[0],"op":"plan","suite":statement[6],"candidate":pins,"height":1,"head":statement[4],
        "statement":statement,"scope":"detached_handover_only","ledger_replayed":false,"approved":false,
        "genesis_signatures":3,"issued_period":0,"issued":10_000_000_000_000u64,"mint":0,"balance_delta":0,
        "chain_write":false,"local_write":false,"operator_model":"single","independent_control":null,
        "external_pins_authenticated":null,"issuer_authorized":null,"current":null,"runtime":null,
        "sign":false,"install":false,"activation":false,"authority":[],"ready":false,"retry":false})
}

pub(crate) fn packet_for(p: Value, start: u64) -> (Value, Value, Vec<String>) {
    let s = &p["statement"];
    let (mut row, raw) = sample(start);
    let raw = raw.replace(&row[0].to_string(), &p["candidate"].to_string());
    row[0] = p["candidate"].clone();
    row[1] = encode(&raw);
    row[4]["candidate"] = p["candidate"].clone();
    let binding = hex::encode(Sha256::digest(raw.as_bytes()));
    row[4]["challenge_sha256"] = json!(binding);
    let mut bytes = vec![];
    let mut messages = vec![];
    for (slot, purpose) in [
        (4, "prepare"),
        (5, "vote"),
        (8, "receipt"),
        (9, "checkpoint"),
        (13, "transfer"),
        (14, "transfer"),
        (15, "checkpoint"),
    ] {
        let role = &s[10][slot];
        let subject = digest(&json!([ID, role, binding]));
        let scope = format!(
            r#"{{"purpose":"{purpose}","height":2,"parent":"{HEAD}","subject_sha256":"{subject}"}}"#
        );
        let mut prefix = json!([ID, s[1], s[2], s[3], s[11][slot]]).to_string();
        assert_eq!(prefix.pop(), Some(']'));
        let raw = format!("{prefix},{scope}]");
        messages.push(json!([role, encode(&raw)]));
        bytes.push(raw);
    }
    let q = json!({"id":ID,"suite":s[6],"challenge":row[1],"messages":messages,
        "sign":false,"retry":false,"authority":[]});
    (
        json!([row[0], row[1], row[2], row[3], s, format!("{q}\n"), row[4]]),
        q,
        bytes,
    )
}
