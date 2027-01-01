use super::super::check;
use super::{
    Digest, KeyPair, ML_DSA_87_SIGNING, Packet, PqdsaKeyPair, Sha256, Value, digest, encode, json,
    packet_for, plan,
};

const LIVE: [usize; 7] = [4, 5, 8, 9, 13, 14, 15];

fn sign(group: &[PqdsaKeyPair], msg: &str) -> Value {
    let mut rows = vec![];
    for (i, key) in group.iter().enumerate() {
        let mut bytes = vec![0; 4627];
        assert_eq!(key.sign(msg.as_bytes(), &mut bytes).unwrap(), 4627);
        rows.push(json!([i, encode(bytes)]));
    }
    json!(rows)
}

fn packet(change: &str) -> (Packet, Vec<usize>, Vec<usize>) {
    let mut p = plan();
    let mut groups = vec![];
    for slot in 1usize..=15 {
        let purpose = match slot {
            1..=3 | 12 => "update",
            4 => "prepare",
            5 => "vote",
            6 | 13 | 14 => "transfer",
            7 => "credit",
            8 => "receipt",
            9 | 15 => "checkpoint",
            10 => "recovery",
            11 => "release",
            _ => unreachable!(),
        };
        let (seed, n, threshold) = match (slot, change) {
            (1, _) => (10, 2, 1),
            (4 | 5 | 9, _) => (40, 3, 3),
            (10, "recovery") => (100, 4, 2),
            (10, _) => (100, 4, 3),
            (15, _) => (150, 4, 3),
            (12, "overlap") => (10, 1, 1),
            (6, _) => (60, 2, 1),
            _ => ((slot * 10) as u8, 1, 1),
        };
        let group = (seed..seed + n)
            .map(|x| PqdsaKeyPair::from_seed(&ML_DSA_87_SIGNING, &[x; 32]).unwrap())
            .collect::<Vec<_>>();
        let keys = json!(
            group
                .iter()
                .map(|k| encode(k.public_key().as_ref()))
                .collect::<Vec<_>>()
        );
        let s = &p["statement"];
        let (version, chain, genesis, policy) = (&s[6], &s[1], &s[2], &s[3]);
        let algorithm = if slot == 11 && change == "downgrade" {
            "ML-DSA-65"
        } else {
            "ML-DSA-87"
        };
        let purpose = if slot == 2 && change == "role" {
            "transfer"
        } else {
            purpose
        };
        let trust = format!(
            r#"{{"version":{version},"algorithm":"{algorithm}","chain":{chain},"genesis":{genesis},"policy":{policy},"purpose":"{purpose}","start":2,"end":9,"threshold":{threshold},"keys":{keys}}}"#
        );
        p["statement"][11][slot] = json!(hex::encode(Sha256::digest(&trust)));
        groups.push((group, serde_json::from_str::<Value>(&trust).unwrap()));
    }
    for (i, slot) in [1, 2, 3, 15].into_iter().enumerate() {
        p["candidate"][i] = p["statement"][11][slot].clone();
    }
    p["candidate"][5] = json!(digest(&p["statement"]));
    let (v, prompt, messages) = packet_for(p, 100);
    let s = &v[4];
    let mut rows = vec![s.clone(), prompt, v[6].clone()];
    let mut history = vec![];
    let mut current = vec![];
    for (i, (keys, trust)) in groups.into_iter().enumerate() {
        let slot = i + 1;
        let purpose = &trust["purpose"];
        rows.push(trust.clone());
        if slot < 15 {
            let binding = if change == "binding" && slot == 2 {
                &v[0][4]
            } else {
                &v[0][5]
            };
            let subject = digest(&json!([s[0], s[10][slot], binding, null]));
            let parent = &s[4];
            let scope = format!(
                r#"{{"purpose":{purpose},"height":2,"parent":{parent},"subject_sha256":"{subject}"}}"#
            );
            let mut prefix = json!([s[0], s[1], s[2], s[3], s[11][slot]]).to_string();
            assert_eq!(prefix.pop(), Some(']'));
            let n = if slot == 1 || slot == 6 && change == "missing" {
                1
            } else {
                keys.len()
            };
            rows[2]["archived"][slot] = json!(n);
            history.push(rows.len());
            rows.push(sign(&keys[..n], &format!("{prefix},{scope}]")));
        }
        if let Some(index) = LIVE.iter().position(|&x| x == slot) {
            current.push(rows.len());
            let n = v[6]["signature_counts"][index].as_u64().unwrap() as usize;
            rows.push(sign(&keys[..n], &messages[index]));
        }
    }
    let packet = Packet {
        pins: serde_json::from_value(v[0].clone()).unwrap(),
        challenge: v[6]["challenge_sha256"].as_str().unwrap().into(),
        rows,
    };
    (packet, history, current)
}

fn args(p: &Packet, now: &str, elapsed: &str) -> Vec<String> {
    let mut args = vec!["1".to_string()];
    args.extend(p.pins.clone());
    args.extend([p.challenge.clone(), now.into(), elapsed.into()]);
    args
}

#[test]
fn both_message_domains_and_external_observation_are_mandatory() {
    let (mut p, prior, live) = packet("");
    let wire = p.wire();
    let a = args(&p, "189", "89");
    let output = check(&a, wire.as_bytes()).unwrap();
    assert_eq!(
        output["appointments"]["signature_counts"],
        json!([1, 1, 1, 3, 3, 2, 1, 1, 3, 4, 1, 1, 1, 1])
    );
    assert_eq!(output["signature_counts"], p.rows[2]["signature_counts"]);
    assert_eq!(output["window"]["clock_authenticated"], false);
    for key in [
        "activation",
        "ready",
        "write",
        "retry",
        "sign",
        "archive_verified",
        "retiring_validators_verified",
        "report_authenticated",
    ] {
        assert_eq!(output[key], false)
    }
    for key in [
        "current",
        "issuer_authorized",
        "external_pins_authenticated",
        "ledger_replayed",
    ] {
        assert_eq!(output.get(key), Some(&Value::Null))
    }
    assert_eq!(output["authority"], json!([]));
    assert!(p.read(&wire).is_none());
    assert!(check(&a[..a.len() - 1], wire.as_bytes()).is_none());
    for (now, elapsed) in [
        ("100", "0"),
        ("190", "0"),
        ("101", "90"),
        ("101", "+1"),
        ("0101", "1"),
        ("101", "18446744073709551616"),
    ] {
        assert!(check(&args(&p, now, elapsed), wire.as_bytes()).is_none());
    }
    for i in 1..=7 {
        let mut changed = a.clone();
        changed[i] = "d".repeat(64);
        assert!(check(&changed, wire.as_bytes()).is_none());
    }
    for idx in prior.iter().chain(&live).copied() {
        let saved = p.rows[idx].clone();
        p.rows[idx][0][1] = encode([0u8; 4627]);
        assert!(check(&a, p.wire().as_bytes()).is_none());
        p.rows[idx] = saved;
    }
    for (i, slot) in LIVE[..6].iter().enumerate() {
        let j = prior[*slot - 1];
        p.rows.swap(live[i], j);
        assert!(check(&a, p.wire().as_bytes()).is_none());
        p.rows.swap(live[i], j);
    }
    for bad in [
        wire.trim_end().to_string(),
        wire.clone() + "\n",
        wire.replacen("\"keys\":", "\"keys\":[],\"keys\":", 1),
    ] {
        assert!(check(&a, bad.as_bytes()).is_none());
    }
    p.rows[2]["archived"][1] = json!(2);
    assert!(check(&a, p.wire().as_bytes()).is_none());
}

#[test]
fn signed_counts_are_insufficient_without_scoped_distinct_rosters() {
    for name in [
        "role",
        "downgrade",
        "recovery",
        "overlap",
        "missing",
        "binding",
    ] {
        let (p, _, _) = packet(name);
        assert!(
            check(&args(&p, "102", "2"), p.wire().as_bytes()).is_none(),
            "{name}"
        );
    }
}

#[test]
fn archive_binding_requires_the_opening_even_if_all_new_signatures_match() {
    let (p, _, _) = packet("");
    let mut argv = args(&p, "101", "1");
    let wire = p.wire();
    assert!(check(&argv, wire.as_bytes()).unwrap()["signatures_verified"] == true);
    argv[0] = "2".into();
    assert!(check(&argv, wire.as_bytes()).is_none());
    assert!(check(&argv, &[0u8; 1][..]).is_none());
    assert!(check(&argv[..1], wire.as_bytes()).is_none());
    assert!(check(&["2".into(), "0".into()], wire.as_bytes()).is_none());
    let spec = super::super::opening_contract();
    assert_eq!(spec["source"], json!([17, 88, 2]));
    assert_eq!(spec["archive"][0], 1616866);
    assert_eq!(spec["suite"], "wtn.native.ml-dsa-87.1");
    assert_eq!(spec["proof"], "proof/ledger/custody_opening.smt2");
    assert_eq!(spec["authority"], json!([]));
    assert_eq!(spec["current"], Value::Null);
}
