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
