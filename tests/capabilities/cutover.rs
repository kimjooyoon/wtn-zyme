use super::*;

const FILES: [[&str; 2]; 9] = [
    ["wallet", "wtn"],
    ["validator", "wtn-chain"],
    ["award", "wtn-credit"],
    ["recovery_verifier", "wtn-asset"],
    ["treasury_operator", "wtn-operator"],
    ["reserve_identity", "wtn-reserve-id"],
    ["genesis_verifier", "wtn-verify-signatures"],
    ["annual_policy", "annual"],
    ["audit", "audit"],
];

fn inventory(absent: usize) -> Value {
    let images: Vec<_> = FILES
        .iter()
        .enumerate()
        .map(|(i, [role, name])| {
            if absent & (1 << i) == 0 {
                json!([role, name, "observed", 21, "ad".repeat(32)])
            } else {
                json!([role, name, "absent", null, null])
            }
        })
        .collect();
    let next = if absent == 0 {
        "independent_image_review"
    } else {
        "incomplete_image_set"
    };
    json!({"id":"wtn.native.pq-images.2","basis":"operator_files_only","images":images,
        "complete":absent==0,"next":next,"runtime":null,"legacy_disabled":null,
        "issuer_authorized":null,"current":null,"authority":[],"ready":false,"activation":false,
        "sign":false,"retry":false})
}

fn preview(input: &Value) -> Value {
    let row = Agent::preview_task(&json!("pq_cutover"), &json!([input])).unwrap();
    assert_eq!(row[0]["authority"], "none");
    assert_eq!(row[0]["dispatch"], false);
    let r = &row[0]["preview"];
    for key in ["ready", "sign", "retry"] {
        assert_eq!(r[key], false);
    }
    assert_eq!(r["authority"], json!([]));
    assert_eq!(r["current"], Value::Null);
    r.clone()
}

#[test]
fn cutover_graph_routes_to_wtn_without_granting_authority() {
    let mut a = fresh();
    for term in [
        "pq_cutover",
        "ml-dsa-87",
        "ML-DSA-87",
        "ML-DSA-65",
        "pq-anchor",
        "pq-action",
    ] {
        let hits = all(&mut a, json!(["search", term]));
        assert_eq!(hits[0][1], "checkpoint.cutover", "{term}: {hits:?}");
    }
    let view = all(&mut a, json!(["show", "wtn-zyme#checkpoint.cutover"]));
    assert_eq!(view[1]["args"][1], "pq_cutover");
    let cmd = preview(&json!(0));
    assert_eq!(cmd["argv"], json!(["wtn-asset", "pq-cutover", "BIN_DIR"]));
    assert_eq!(cmd["hold_exit"], 2);
    assert_eq!(
        preview(&json!(1))["stdin"],
        json!(["policy.json", "1.ml65"])
    );
    let spec = preview(&json!(2));
    assert_eq!(spec["to"], "wtn.native.ml-dsa-87.1");
    assert_eq!(spec["from"], "wtn.native.ml-dsa-65.1");
    assert_eq!(spec["v"], 2);
    let action = preview(&json!(3));
    assert_eq!(action["argv"], spec["argv"]);
    assert_eq!(action["id"], "wtn.native.pq-action.1");
    assert_eq!(
        action["pointer"],
        format!("{}/finality/action", spec["pointer"].as_str().unwrap())
    );
    for mode in 0..4 {
        let call =
            json!({"call":"task","args":["run","pq_cutover",[mode]],"tokens":384,"remaining":4096});
        let page = a.tool(&call);
        assert_eq!(page["data"][0]["preview"], preview(&json!(mode)), "{page}");
        assert!(page.get("next").is_none());
    }
    let v = inventory(13);
    let wire = json!([71, [["pq_cutover", [v]]]]);
    let expected = a.request(&wire).unwrap();
    assert_eq!(expected[2][0][0]["preview"], preview(&v));
    let bytes = serde_json::to_vec(&expected).unwrap();
    assert!(bytes.len() <= 384);
    assert!(!String::from_utf8(bytes).unwrap().contains(&"ad".repeat(32)));
}

#[test]
fn cutover_every_inventory_subset_retains_only_missing_status() {
    for mask in 0..512usize {
        let v = inventory(mask);
        let result = preview(&v);
        let expected: Vec<_> = (0..9).filter(|i| mask & (1 << i) != 0).collect();
        assert_eq!(
            result["first"],
            json!(expected.first().map(|&i: &usize| FILES[i][1]))
        );
        let blocked = if mask == 0 {
            json!({})
        } else {
            json!({"absent":expected})
        };
        assert_eq!(result["blocked_rows"], blocked);
        assert_eq!(result["next"], v["next"]);
        assert_eq!(result["verified"], false);
    }
    for s in ["unknown", "refused", "changed"] {
        let mut v = inventory(1);
        v["images"][0][2] = json!(s);
        assert_eq!(preview(&v)["blocked_rows"], json!({(s):[0]}));
    }
    let mut v = inventory(511);
    for (i, status) in ["unknown", "refused", "changed"].iter().enumerate() {
        v["images"][i][2] = json!(status);
    }
    let page = fresh().tool(
        &json!({"call":"task","args":["run","pq_cutover",[v]],"tokens":384,"remaining":4096}),
    );
    assert_eq!(page["data"][0]["preview"], preview(&v), "{page}");
    assert!(page.get("next").is_none());
}

#[test]
fn cutover_refuses_substitutions_and_self_asserted_authority() {
    let refuse =
        |v: Value| assert!(Agent::preview_task(&json!("pq_cutover"), &json!([v])).is_err());
    for x in [
        json!(4),
        json!(-1),
        json!(0.0),
        json!(true),
        json!("0"),
        json!([]),
        Value::Null,
    ] {
        refuse(x);
    }
    for key in [
        "sign",
        "ready",
        "activation",
        "retry",
        "authority",
        "runtime",
        "issuer_authorized",
        "current",
        "legacy_disabled",
        "complete",
        "next",
        "basis",
        "id",
    ] {
        let mut v = inventory(1);
        v[key] = json!(true);
        refuse(v);
    }
    for i in 0..9 {
        let mut v = inventory(0);
        v["images"].as_array_mut().unwrap().swap(i, (i + 1) % 9);
        refuse(v);
        for (j, x) in [
            json!("other"),
            json!("other"),
            json!("absent"),
            json!(0),
            json!("invalid"),
        ]
        .into_iter()
        .enumerate()
        {
            let mut v = inventory(0);
            v["images"][i][j] = x;
            refuse(v);
        }
    }
}

use crate::custody::fixture::{digest, plan};
use wtn_zyme::checkpoint::{cutover_compare, cutover_contract};

fn frame(missing: usize, changed: usize) -> Value {
    let mut value = inventory(missing);
    let mut plan = plan();
    let s = &plan["statement"];
    let mut items = vec![];
    for i in 0..9 {
        if missing & (1 << i) != 0 {
            continue;
        }
        let row = &mut value["images"][i];
        let key = digest(&json!([i, changed & (1 << i)]));
        row[4] = json!(key);
        items.push(json!([row[0], row[1], row[3], key]));
    }
    if missing != 0 {
        value["artifact"] = Value::Null;
        value["artifact_sha256"] = Value::Null;
    } else {
        value["artifact"] = json!([value["id"], s[1], s[2], s[3], items]);
        value["artifact_sha256"] = json!(digest(&value["artifact"]));
    }
    plan["statement"][9] = value["artifact_sha256"].clone();
    plan["candidate"][4] = value["artifact_sha256"].clone();
    plan["candidate"][5] = json!(digest(&plan["statement"]));
    json!([plan["candidate"], plan, value])
}

fn packet(v: &Value) -> (Vec<String>, Vec<u8>) {
    let pins = serde_json::from_value(v[0].clone()).unwrap();
    let mut wire = Vec::new();
    for k in 1..=3 {
        serde_json::to_writer(&mut wire, &v[k]).unwrap();
        wire.push(b'\n');
    }
    (pins, wire)
}

#[test]
fn cutover_image_plan_reports_every_role_change_and_missing_set() {
    let mut v = frame(0, 0);
    v.as_array_mut().unwrap().push(Value::Null);
    for mask in 0..512 {
        let positions: Vec<_> = (0..9).filter(|i| mask & (1 << i) != 0).collect();
        v[3] = frame(0, mask)[2].take();
        let r = preview(&v);
        assert_eq!(r["changed"], json!(positions));
        assert_eq!(r["unknown"], json!([]));
        assert_eq!(
            r["next"],
            if mask == 0 {
                "verify_runtime_identity"
            } else if mask & 15 != 0 {
                "review_base_and_dependents"
            } else {
                "review_runtime_and_plan"
            }
        );
        assert_eq!(r["result"], if mask == 0 { "equal" } else { "changed" });
        if mask != 0 {
            v[3] = frame(mask, 511)[2].take();
            let r = preview(&v);
            assert_eq!(r["result"], "unknown");
            assert_eq!(r["unknown"], json!(positions));
            assert_eq!(
                r["changed"],
                json!(
                    (0..9)
                        .filter(|i| !positions.contains(i))
                        .collect::<Vec<_>>()
                )
            );
        }
    }
}

#[test]
fn cutover_image_scope_and_canonical_bytes() {
    let mut v = frame(0, 0);
    v.as_array_mut().unwrap().push(frame(0, 0)[2].take());
    let (pins, wire) = packet(&v);
    let ok = cutover_compare(&pins, &wire[..]).unwrap();
    assert_eq!(ok, preview(&v));
    for k in ["ready", "verified", "activation", "write", "sign", "retry"] {
        assert_eq!(ok[k], false)
    }
    for k in ["current", "runtime", "external_pins_authenticated"] {
        assert!(ok.get(k).unwrap().is_null())
    }
    assert_eq!(ok["authority"], json!([]));
    for n in 0..6 {
        let mut wrong = pins.clone();
        wrong[n] = digest(&json!(n));
        assert!(cutover_compare(&wrong, &wire[..]).is_err());
    }
    for bytes in [
        wire[..wire.len() - 1].to_vec(),
        [&wire[..], b"\n"].concat(),
        [b" ".as_slice(), &wire].concat(),
        [b"{\"activation\":false,".as_slice(), &wire[1..]].concat(),
        [vec![b' '; 8192], wire].concat(),
    ] {
        assert!(cutover_compare(&pins, &bytes[..]).is_err())
    }
    for side in [2, 3] {
        let rejects =
            |a: &Value| assert!(Agent::preview_task(&json!("pq_cutover"), &json!([a])).is_err());
        for field in ["artifact", "authority", "extra", "artifact_sha256", "ready"] {
            let mut bad = v.clone();
            bad[side][field] = json!(true);
            rejects(&bad);
        }
        for i in 0..4 {
            let mut bad = v.clone();
            bad[side]["artifact"][i] = json!("other");
            bad[side]["artifact_sha256"] = json!(digest(&bad[side]["artifact"]));
            rejects(&bad);
        }
        for i in 0..9 {
            let mut bad = v.clone();
            bad[side]["images"][i][3] = json!(22);
            rejects(&bad);
            bad[side]["artifact"][4][i][2] = json!(22);
            rejects(&bad);
        }
    }
    let mut other = frame(0, 1);
    other.as_array_mut().unwrap().push(frame(0, 1)[2].take());
    other[0] = v[0].clone();
    assert!(Agent::preview_task(&json!("pq_cutover"), &json!([other])).is_err());
    v[2] = frame(0, 16)[2].take();
    assert!(Agent::preview_task(&json!("pq_cutover"), &json!([v])).is_err());
}

#[test]
fn cutover_binding_is_discoverable_without_disclosing_images() {
    let mut a = fresh();
    let h = all(&mut a, json!(["search", "image_manifest"]));
    assert_eq!(h[0][1], "checkpoint.cutover");
    let spec = cutover_contract();
    assert_eq!(spec["source"], json!([17, 88, 3]));
    assert_eq!(preview(&json!([4]))["proof"], spec["proof"]);
    let guards = json!([
        "guard",
        "checkpoint.cutover",
        "checked_by",
        "src/cutover/images.rs",
        "checkpoint.cutover",
        "checked_by",
        spec["proof"],
        "checkpoint.handover",
        "checked_by",
        spec["proof"]
    ]);
    assert_eq!(all(&mut a, guards), [json!([1, 3])]);
    let mut v = frame(0, 0);
    v.as_array_mut().unwrap().push(frame(511, 0)[2].take());
    for data in [json!([4]), v] {
        let res=a.tool(&json!({"call":"task","args":["run","pq_cutover",[data]],"tokens":512,"remaining":2048}));
        assert_eq!(res["data"][0]["preview"], preview(&data), "{res}");
        assert!(res.get("next").is_none());
        assert!(!res.to_string().contains("artifact_sha256"));
        assert!(!res.to_string().contains("statement"));
    }
}
