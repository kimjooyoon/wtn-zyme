use super::checkpoint::original::window;
use super::*;
use sha2::{Digest, Sha256};

fn digest(v: &Value) -> String {
    hex::encode(Sha256::digest(serde_json::to_vec(v).unwrap()))
}

fn preview(input: &Value) -> Option<Value> {
    let row = Agent::preview_task(&json!("pq_handover"), &json!([input])).ok()?;
    assert_eq!(row[0]["authority"], "none");
    assert_eq!(row[0]["dispatch"], false);
    let view = &row[0]["preview"];
    for key in ["activation", "verified", "sign", "ready", "write", "retry"] {
        assert_eq!(view[key], false);
    }
    assert_eq!(view["authority"], json!([]));
    assert_eq!(view["current"], Value::Null);
    for k in ["candidate", "statement", "signature_counts", "head"] {
        assert!(view.get(k).is_none());
    }
    Some(view.clone())
}

pub(super) fn plan() -> Value {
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

fn report(op: &str) -> Value {
    let mut v = plan();
    v.as_object_mut().unwrap().remove("statement");
    v["op"] = json!(op);
    v["local_write"] = json!(op == "stage");
    v["signature_counts"] = json!([3, 1, 1, 1, 3, 3, 1, 1, 1, 3, 3, 1, 1, 1, 1, 3]);
    v["checked_at"] = json!(100);
    v["expires_at"] = json!(190);
    v["challenge_verified"] = json!(true);
    v["next"] = json!("read");
    json!([op, v["candidate"], 101, 1, v])
}

#[test]
fn discover_without_new_authority() {
    let mut agent = fresh();
    for term in ["pq_handover", "pq-handover", "external_latest"] {
        let hits = all(&mut agent, json!(["search", term]));
        assert_eq!(hits[0][1], "checkpoint.handover", "{term}");
    }
    let guards = json!([
        "guard",
        "checkpoint.cutover",
        "offers",
        "checkpoint.handover",
        "checkpoint.handover",
        "uses",
        "checkpoint.observe",
        "checkpoint.handover",
        "checked_by",
        "proof/ledger/handover.smt2",
        "checkpoint.handover",
        "excludes",
        "retry_uncertain_write"
    ]);
    assert_eq!(all(&mut agent, guards), [json!([1, 4])]);
    for input in [json!(0), json!(1), plan(), report("read"), report("stage")] {
        let expected = preview(&input).unwrap();
        let out=agent.tool(&json!({"call":"task","args":["run","pq_handover",[input]],"tokens":512,"remaining":2048}));
        assert_eq!(out["data"][0]["preview"], expected, "{out}");
        assert!(out.get("next").is_none());
    }
    assert_eq!(preview(&json!(0)).unwrap()["hold_exit"], 2);
    assert_eq!(
        preview(&json!(1)).unwrap()["pins"]
            .as_array()
            .unwrap()
            .len(),
        6
    );
    assert!(preview(&json!({"id":"wtn.native.pq-handover.1"})).is_none());
}

#[test]
fn plan_binds_header_images_people_and_order_without_learning_pins() {
    let v = plan();
    assert_eq!(preview(&v).unwrap()["use_candidate_as_pin"], false);
    for i in 0..6 {
        let mut bad = v.clone();
        bad["candidate"][i] = json!("f".repeat(64));
        assert!(preview(&bad).is_none());
    }
    for i in 0..=11 {
        let mut bad = v.clone();
        let s = &mut bad["statement"];
        if i == 11 {
            s[11][10] = s[11][11].clone();
        } else if i == 10 {
            s[10].as_array_mut().unwrap().swap(1, 2);
        } else {
            s[i] = json!("f".repeat(64));
        }
        bad["candidate"][5] = json!(digest(s));
        assert!(preview(&bad).is_none());
    }
    for i in [1, 2, 3, 15] {
        let mut bad = v.clone();
        bad["statement"][11][i] = json!("a".repeat(64));
        bad["candidate"][5] = json!(digest(&bad["statement"]));
        assert!(preview(&bad).is_none());
    }
}

#[test]
fn bind_operation_and_refuse_partial_or_extra_claims() {
    for mode in ["stage", "read"] {
        let v = report(mode);
        for i in 0..6 {
            let mut bad = v.clone();
            bad[1][i] = json!("f".repeat(64));
            assert!(preview(&bad).is_none());
        }
        for x in [
            json!("0".repeat(64)),
            json!("A".repeat(64)),
            json!("abc"),
            v[1][1].clone(),
        ] {
            let mut bad = v.clone();
            bad[1][0] = x.clone();
            bad[4]["candidate"][0] = x;
            assert!(preview(&bad).is_none());
        }
        for key in v[4].as_object().unwrap().keys() {
            let mut bad = v.clone();
            bad[4].as_object_mut().unwrap().remove(key);
            assert!(preview(&bad).is_none(), "{key}");
        }
        for (k, x) in [
            ("local_write", json!(mode == "read")),
            ("authority", json!(["write"])),
            ("current", json!(true)),
            ("extra", json!(null)),
            ("challenge_verified", json!(false)),
            ("issued", json!(1)),
            ("suite", json!("wtn.native.ml-dsa-65.1")),
        ] {
            let mut bad = v.clone();
            bad[4][k] = x;
            assert!(preview(&bad).is_none());
        }
        for i in 0..16 {
            for n in [0, 1, 2, 3, 4, 64, 65] {
                let mut c = v.clone();
                c[4]["signature_counts"][i] = json!(n);
                let valid = match i {
                    0 | 4 | 5 | 9 => n == 3,
                    10 | 15 => (3..=64).contains(&n),
                    _ => (1..=64).contains(&n),
                };
                assert_eq!(preview(&c).is_some(), valid, "{i} {n}");
            }
        }
        let mut lost = v;
        lost[4] = Value::Null;
        let hold = preview(&lost).unwrap();
        assert_eq!(hold["result"], "unknown");
        assert_eq!(hold["next"], "fresh_read");
        lost[0] = json!("retry");
        assert!(preview(&lost).is_none());
    }
}

#[test]
fn compare_to_original_window_after_loss_restart_expiry_and_overflow() {
    const M: u64 = u64::MAX;
    for mode in ["read", "stage"] {
        let mut v = report(mode);
        for end in [0, 89, 90, 190, M - 210, M - 209, M] {
            let start = end.saturating_sub(90);
            let ticks = [
                start.saturating_sub(1),
                start,
                end.saturating_sub(1),
                end,
                M,
            ];
            for checked in ticks {
                for now in ticks {
                    for elapsed in [0, 89, 90, M] {
                        v[2] = json!(now);
                        v[3] = json!(elapsed);
                        v[4]["checked_at"] = json!(checked);
                        v[4]["expires_at"] = json!(end);
                        let view = preview(&v);
                        if end < 90 || window([start, start, end, checked, 0]).is_err() {
                            assert!(view.is_none());
                        } else {
                            let within = window([start, checked, end, now, elapsed]).is_ok();
                            let view = view.unwrap();
                            assert_eq!(view["within_window"], within);
                            assert_eq!(
                                view["next"],
                                if within && mode == "read" {
                                    "independent_checkpoint_review"
                                } else {
                                    "fresh_read"
                                }
                            );
                        }
                    }
                }
            }
        }
    }
}
