use super::checkpoint::original::window;
use super::*;
use sha2::{Digest, Sha256};

const HEAD: &str = "992cd0ed74b4a320d92f130d4d990ed7cd7094d71d6203f95571b5c630b93c83";
const ID: &str = "wtn.native.pq-custody.1";
#[path = "custody/prompt.rs"]
mod prompt;
fn encode(raw: &str) -> Value {
    const CHARSET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut data = String::new();
    for c in raw.as_bytes().chunks(3) {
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

fn sample(start: u64) -> (Value, String) {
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

fn preview(input: &Value) -> Option<Value> {
    let row = Agent::preview_task(&json!("pq_custody"), &json!([input])).ok()?;
    assert_eq!(row[0]["authority"], "none");
    assert_eq!(row[0]["dispatch"], false);
    let out = &row[0]["preview"];
    for key in ["activation", "ready", "verified", "write", "retry", "sign"] {
        assert_eq!(out[key], false);
    }
    for key in [
        "challenge_sha256",
        "nonce",
        "opening",
        "head",
        "candidate",
        "archived",
        "signature_counts",
        "recipient_net",
        "distributable",
    ] {
        assert!(out.get(key).is_none());
    }
    assert_eq!(out["current"], Value::Null);
    assert_eq!(out["authority"], json!([]));
    Some(out.clone())
}

#[test]
fn lookup_then_bounded_read() {
    let mut agent = fresh();
    for term in ["pq_custody", "pq-custody"] {
        assert_eq!(
            all(&mut agent, json!(["search", term]))[0][1],
            "checkpoint.custody"
        );
    }
    let edges = json!([
        "guard",
        "checkpoint.handover",
        "offers",
        "checkpoint.custody",
        "checkpoint.custody",
        "uses",
        "checkpoint.observe",
        "checkpoint.custody",
        "checked_by",
        "proof/ledger/custody.smt2",
        "checkpoint.custody",
        "excludes",
        "retry_uncertain_write"
    ]);
    assert_eq!(all(&mut agent, edges), [json!([1, 4])]);
    for input in [json!(0), json!(1), sample(100).0] {
        let expected = preview(&input).unwrap();
        let row=agent.tool(&json!({"call":"task","args":["run","pq_custody",[input]],"tokens":512,"remaining":2048}));
        assert_eq!(row["data"][0]["preview"], expected, "{row}");
        assert!(row.get("next").is_none());
    }
    let mut missing = sample(100).0;
    missing[4] = Value::Null;
    assert_eq!(preview(&missing).unwrap()["next"], "fresh_read");
}

#[test]
fn binds_exact_original_bytes_and_refuses_new_authority() {
    let (v, raw) = sample(42);
    for key in v[4].as_object().unwrap().keys() {
        let mut x = v.clone();
        x[4].as_object_mut().unwrap().remove(key);
        assert!(preview(&x).is_none(), "{key}");
    }
    for (k, x) in [
        ("suite", json!("wtn.native.ml-dsa-65.1")),
        ("extra", Value::Null),
        ("height", json!(2)),
        ("ready", json!(true)),
        ("activation", json!(true)),
        ("current", json!(true)),
        ("authority", json!(["credit"])),
        ("retry", json!(true)),
        ("balance_delta", json!(1)),
        ("challenge_sha256", json!("0".repeat(64))),
        ("checked_at", json!(41)),
        ("expires_at", json!(133)),
    ] {
        let mut bad = v.clone();
        bad[4][k] = x;
        assert!(preview(&bad).is_none(), "{k}");
    }
    for wrong in [
        raw.replace("read_only", "stage"),
        raw.replace(HEAD, &"d".repeat(64)),
        raw.replace("5000000000000", "5000000000001"),
        raw.replace("free\":0", "free\":1"),
        raw.replace("\"free\":0", "\"free\":1,\"free\":0"),
        format!("{raw} "),
        raw.replace(&"c".repeat(64), &"0".repeat(64)),
        raw.replace(",42,132]", ",43,132]"),
    ] {
        let mut x = v.clone();
        x[1] = encode(&wrong);
        x[4]["challenge_sha256"] = json!(hex::encode(Sha256::digest(&wrong)));
        if let Ok(y) = serde_json::from_str::<Value>(&wrong) {
            x[4]["opening"] = y[5].clone()
        }
        assert!(preview(&x).is_none());
    }
    for other in [
        Value::Null,
        json!(""),
        json!("A".repeat(2048)),
        json!("=".repeat(1120)),
        json!(format!("{}\n", v[1].as_str().unwrap())),
        sample(43).0[1].clone(),
    ] {
        let mut x = v.clone();
        x[1] = other;
        assert!(preview(&x).is_none());
    }
    for i in 0..6 {
        let mut x = v.clone();
        x[0][i] = json!("9".repeat(64));
        x[4]["candidate"] = x[0].clone();
        assert!(preview(&x).is_none())
    }
}

#[test]
fn exact_roles_and_possession_limits() {
    let v = sample(99).0;
    for (name, size) in [("signature_counts", 7), ("archived", 15)] {
        for i in 0..size {
            for n in [0, 65] {
                let mut x = v.clone();
                x[4][name][i] = json!(n);
                assert!(preview(&x).is_none(), "{name}/{i}/{n}");
            }
        }
    }
    for i in 0..7 {
        let mut x = v.clone();
        x[4]["signature_counts"][i] = json!(2);
        assert!(preview(&x).is_none());
        let mut y = v.clone();
        y[4]["live_roles"]
            .as_array_mut()
            .unwrap()
            .swap(i, (i + 1) % 7);
        assert!(preview(&y).is_none());
    }
    let mut x = v;
    x[4]["archived"][13] = json!(2);
    x[4]["signature_counts"][4] = json!(2);
    assert_eq!(preview(&x).unwrap()["reason"], "opening_only");
}

#[test]
fn compare_with_wtn_clock_and_hold_after_restart() {
    for start in [1, 10, 100, 1000, u64::MAX - 300, u64::MAX - 299] {
        let (mut x, _) = sample(start);
        for now in [start, start + 1, start + 89, start + 90, u64::MAX] {
            for age in [0, 89, 90, u64::MAX] {
                x[2] = json!(now);
                x[3] = json!(age);
                let view = preview(&x);
                if window([start, start, start + 90, start + 1, 0]).is_err() {
                    assert!(view.is_none());
                    continue;
                }
                let within = window([start, start + 1, start + 90, now, age]).is_ok();
                let out = view.unwrap();
                assert_eq!(out["within_window"], within);
                assert_eq!(
                    out["next"],
                    if within {
                        "independent_checkpoint_review"
                    } else {
                        "fresh_read"
                    }
                );
            }
        }
    }
}
