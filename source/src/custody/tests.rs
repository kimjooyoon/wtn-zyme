use super::{Value, json, verify};
use aws_lc_rs::signature::{KeyPair, ML_DSA_87_SIGNING, PqdsaKeyPair};
use fixture::{digest, encode, packet_for, plan};
use sha2::{Digest, Sha256};

#[path = "appointments.rs"]
mod appointments;
#[path = "../../../tests/capabilities/custody/fixture.rs"]
mod fixture;

struct Packet {
    pins: Vec<String>,
    challenge: String,
    rows: Vec<Value>,
}

fn signed(mutation: &str) -> Packet {
    let mut p = plan();
    let mut trusts = vec![];
    let mut groups = vec![];
    let counts = [3, 3, 1, 3, 1, 1, 3];
    for (i, (slot, purpose, first, n)) in [
        (4, "prepare", 1, 3),
        (5, "vote", 1, 3),
        (8, "receipt", 4, 1),
        (9, "checkpoint", 1, 3),
        (13, "transfer", 5, 1),
        (14, "transfer", 6, 1),
        (15, "checkpoint", 7, 4),
    ]
    .into_iter()
    .enumerate()
    {
        let ids = match (slot, mutation) {
            (5, "rotate") => vec![2, 3, 1],
            (15, "overlap") => vec![4, 8, 9, 10],
            (15, "duplicate") => vec![7, 8, 9, 9],
            _ => (first..first + n).collect(),
        };
        let group = ids
            .into_iter()
            .map(|id| PqdsaKeyPair::from_seed(&ML_DSA_87_SIGNING, &[id; 32]).unwrap())
            .collect::<Vec<_>>();
        let keys = json!(
            group
                .iter()
                .map(|k| encode(k.public_key().as_ref()))
                .collect::<Vec<_>>()
        );
        let algorithm = if slot == 8 && mutation == "algorithm" {
            "ML-DSA-65"
        } else {
            "ML-DSA-87"
        };
        let role = if slot == 13 && mutation == "role" {
            "update"
        } else {
            purpose
        };
        let threshold = if slot == 15 && mutation == "quorum" {
            2
        } else {
            counts[i]
        };
        let end = if slot == 4 && mutation == "expired" {
            2
        } else {
            20
        };
        let s = &p["statement"];
        let (version, chain, genesis, policy) = (&s[6], &s[1], &s[2], &s[3]);
        let trust = format!(
            r#"{{"version":{version},"algorithm":"{algorithm}","chain":{chain},"genesis":{genesis},"policy":{policy},"purpose":"{role}","start":2,"end":{end},"threshold":{threshold},"keys":{keys}}}"#
        );
        let pin = hex::encode(Sha256::digest(&trust));
        p["statement"][11][slot] = json!(pin);
        trusts.push(serde_json::from_str::<Value>(&trust).unwrap());
        groups.push(group);
    }
    p["candidate"][3] = p["statement"][11][15].clone();
    p["candidate"][5] = json!(digest(&p["statement"]));
    let (v, prompt, messages) = packet_for(p, 100);
    let mut rows = vec![v[4].clone(), prompt, v[6].clone()];
    for (i, trust) in trusts.into_iter().enumerate() {
        rows.push(trust);
        let mut sigs = vec![];
        for (j, k) in groups[i].iter().take(counts[i]).enumerate() {
            let mut sig = vec![0; 4627];
            assert_eq!(k.sign(messages[i].as_bytes(), &mut sig).unwrap(), 4627);
            sigs.push(json!([j, encode(sig)]));
        }
        rows.push(json!(sigs));
    }
    Packet {
        pins: serde_json::from_value(v[0].clone()).unwrap(),
        challenge: v[6]["challenge_sha256"].as_str().unwrap().into(),
        rows,
    }
}

impl Packet {
    fn wire(&self) -> String {
        self.rows.iter().map(|v| format!("{v}\n")).collect()
    }
    fn read(&self, raw: &str) -> Option<Value> {
        verify(&self.pins, &self.challenge, raw.as_bytes())
    }
}

#[test]
fn all_roles_must_match_independently_retained_scope() {
    let mut p = signed("");
    let wire = p.wire();
    let report = p.read(&wire).unwrap();
    assert_eq!(report["signature_counts"], json!([3, 3, 1, 3, 1, 1, 3]));
    assert_eq!(report["signatures_verified"], true);
    assert_eq!(report["authority"], json!([]));
    for k in [
        "sign",
        "retry",
        "write",
        "activation",
        "ready",
        "report_authenticated",
        "archive_verified",
    ] {
        assert_eq!(report[k], false)
    }
    for k in [
        "current",
        "issuer_authorized",
        "independent_control",
        "ledger_replayed",
    ] {
        assert_eq!(report.get(k), Some(&Value::Null))
    }
    for i in 0..7 {
        let index = 4 + 2 * i;
        let rows = p.rows[index].clone();
        p.rows[index].as_array_mut().unwrap().reverse();
        assert_eq!(p.read(&p.wire()).unwrap(), report);
        p.rows[index] = rows.clone();
        for (j, proof) in rows.as_array().unwrap().iter().enumerate() {
            let mut corrupt = proof[1].as_str().unwrap().to_string();
            let first = if corrupt.starts_with('A') { "B" } else { "A" };
            corrupt.replace_range(..1, first);
            p.rows[index][j][1] = json!(corrupt);
            assert!(p.read(&p.wire()).is_none());
            p.rows[index] = rows.clone();
        }
        p.rows[index][0][0] = json!(64);
        assert!(p.read(&p.wire()).is_none());
        p.rows[index] = rows;
    }
    for i in 0..6 {
        let old = std::mem::replace(&mut p.pins[i], "f".repeat(64));
        assert!(p.read(&wire).is_none());
        p.pins[i] = old;
    }
    p.challenge = "d".repeat(64);
    assert!(p.read(&wire).is_none());
}

#[test]
fn signed_wrong_policy_or_aliased_owners_still_hold() {
    for mutation in [
        "rotate",
        "overlap",
        "duplicate",
        "algorithm",
        "role",
        "quorum",
        "expired",
    ] {
        let p = signed(mutation);
        assert!(p.read(&p.wire()).is_none(), "{mutation}");
    }
}

#[test]
fn refuse_partial_ambiguous_unbounded_or_repeated_proofs() {
    let mut p = signed("");
    let wire = p.wire();
    for bad in [
        wire.trim_end().to_string(),
        wire.clone() + "\n",
        wire.clone() + &wire,
        wire.replacen("\"keys\":", "\"keys\":[],\"keys\":", 1),
        wire.replacen("\"archived\":", "\"archived\":[],\"archived\":", 1),
        wire.replace("ML-DSA-87", "ML-DSA-65"),
        " ".repeat(4097) + &wire,
    ] {
        assert!(p.read(&bad).is_none());
    }
    p.rows[2]["archived"][8] = json!(2);
    assert!(p.read(&p.wire()).is_none());
    p.rows[2]["archived"][8] = json!(1);
    p.rows[4][1] = p.rows[4][0].clone();
    assert!(p.read(&p.wire()).is_none());
}
