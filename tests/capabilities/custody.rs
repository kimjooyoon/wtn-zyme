use super::checkpoint::original::window;
use super::*;
use sha2::{Digest, Sha256};

#[path = "custody/fixture.rs"]
pub(crate) mod fixture;
use fixture::{HEAD, ID, encode, sample};
#[path = "custody/prompt.rs"]
mod prompt;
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
    let page = agent.tool(&json!({
        "call":"find","args":["show","wtn-zyme#checkpoint.custody"],
        "tokens":512,"remaining":2048
    }));
    assert_eq!(page["data"][1]["args"][1], "pq_custody", "{page}");
    assert!(page["next"].is_null(), "{page}");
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
        "checked_by",
        "proof/ledger/custody_quorum.smt2",
        "checkpoint.custody",
        "checked_by",
        "source/src/custody.rs",
        "checkpoint.custody",
        "checked_by",
        "proof/ledger/custody_appointments.smt2",
        "checkpoint.custody",
        "checked_by",
        "src/cutover/custody/evidence/appointments.rs",
        "checkpoint.custody",
        "checked_by",
        "src/cutover/custody/evidence/opening.rs",
        "checkpoint.custody",
        "checked_by",
        "proof/ledger/custody_opening.smt2",
        "checkpoint.custody",
        "excludes",
        "retry_uncertain_write"
    ]);
    assert_eq!(all(&mut agent, edges), [json!([1, 10])]);
    for input in [
        json!(0),
        json!(1),
        json!(3),
        json!(4),
        json!(5),
        sample(100).0,
    ] {
        let expected = preview(&input).unwrap();
        let row=agent.tool(&json!({"call":"task","args":["run","pq_custody",[input]],"tokens":512,"remaining":2048}));
        assert_eq!(row["data"][0]["preview"], expected, "{row}");
        assert!(row.get("next").is_none());
    }
    let contract = preview(&json!(3)).unwrap();
    assert_eq!(contract["source"], json!([17, 88]));
    assert_eq!(contract["suite"], "wtn.native.ml-dsa-87.1");
    let ext = preview(&json!(4)).unwrap();
    assert_eq!(ext["source"], json!([17, 88, 1]));
    assert_eq!(ext["checks"], "appointments_and_custody");
    let bound = preview(&json!(5)).unwrap();
    assert_eq!(bound["source"], contract["opening_archive"]);
    assert_eq!(bound["argv"], json!([17, 88, 2, 0]));
    assert_eq!(bound["wtn"], preview(&json!(0)).unwrap()["wtn"]);
    assert_eq!(bound["wtn"], "f85de2e8b9e6492b1b424c934759cb54342fa7be");
    assert_eq!(
        bound["native_argv"],
        json!(["wtn-asset", "pq-custody", "opening"])
    );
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
