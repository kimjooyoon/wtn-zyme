use super::*;
fn packet(start: u64) -> (Value, Value, Vec<String>) {
    fixture::packet_for(fixture::plan(), start)
}

fn changed(mut v: Value, prompt: &Value) -> Value {
    v[5] = json!(format!("{prompt}\n"));
    v
}

#[test]
fn review_signed_domain_without_requesting_signatures() {
    let (mut v, _, _) = packet(100);
    let brief = preview(&json!(2)).unwrap();
    assert_eq!(brief["checks"], "scope_bytes_only");
    assert_eq!(brief["roles"], v[6]["live_roles"]);
    {
        let mut client = fresh();
        let edges = json!([
            "guard",
            "checkpoint.custody",
            "checked_by",
            "src/cutover/custody/prompt.rs",
            "checkpoint.custody",
            "checked_by",
            "tests/capabilities/custody/prompt.rs",
            "checkpoint.custody",
            "checked_by",
            "tests/capabilities/handover.rs"
        ]);
        assert_eq!(all(&mut client, edges), [json!([1, 3])]);
        let reply = client.tool(
            &json!({"call":"task","args":["run","pq_custody",[v]],"tokens":512,"remaining":2048}),
        );
        assert_eq!(reply["data"][0]["preview"], preview(&v).unwrap());
        assert!(reply.get("next").is_none());
    }
    let read = preview(&v).unwrap();
    assert_eq!(read["matched_requests"], 7);
    assert_eq!(read["next"], "independent_checkpoint_review");
    v[6] = Value::Null;
    assert_eq!(preview(&v).unwrap()["next"], "fresh_read");
    v.as_array_mut().unwrap().pop();
    let p = preview(&v).unwrap();
    assert_eq!(p["basis"], "request_bytes_only");
    assert_eq!(p["next"], "independent_policy_review");
    for k in [
        "messages",
        "challenge",
        "statement",
        "signature",
        "subject_sha256",
    ] {
        assert!(p.get(k).is_none());
    }
    for now in [99, 100, 189, 190, u64::MAX] {
        for age in [0, 89, 90, u64::MAX] {
            let mut x = v.clone();
            x[2] = json!(now);
            x[3] = json!(age);
            let expected = window([100, 100, 190, now, age]).is_ok();
            let p = preview(&x).unwrap();
            assert_eq!(p["within_window"], expected);
            assert_eq!(
                p["next"],
                if expected {
                    "independent_policy_review"
                } else {
                    "fresh_read"
                }
            );
        }
    }
}

#[test]
fn no_partial_role_batch_or_wrong_subject() {
    let (v, q, bytes) = packet(500);
    let (_, other, _) = packet(501);
    for (i, raw) in bytes.iter().enumerate() {
        for j in 0..7 {
            if i == j {
                continue;
            }
            let mut p = q.clone();
            p["messages"][i][1] = q["messages"][j][1].clone();
            assert!(preview(&changed(v.clone(), &p)).is_none());
            p["messages"][i] = q["messages"][j].clone();
            assert!(preview(&changed(v.clone(), &p)).is_none());
        }
        let mut p = q.clone();
        p["messages"][i] = other["messages"][i].clone();
        assert!(preview(&changed(v.clone(), &p)).is_none());
        let mut shortened = q.clone();
        shortened["messages"].as_array_mut().unwrap().remove(i);
        assert!(preview(&changed(v.clone(), &shortened)).is_none());
        let item: Value = serde_json::from_str(raw).unwrap();
        for t in [
            raw.replace(ID, "wtn.native.pq-handover.1"),
            raw.replace("wtn-mainnet", "other"),
            raw.replace(HEAD, &"d".repeat(64)),
            raw.replace("\"height\":2", "\"height\":3"),
            raw.replace(item[4].as_str().unwrap(), &"1".repeat(64)),
            raw.replace("\"purpose\":", "\"purpose\":\"credit\",\"purpose\":"),
            raw.replace(item[5]["subject_sha256"].as_str().unwrap(), &"d".repeat(64)),
            format!("{raw} "),
            item.to_string(),
        ] {
            assert_ne!(raw, &t);
            p["messages"][i] = json!([q["messages"][i][0], encode(&t)]);
            assert!(preview(&changed(v.clone(), &p)).is_none());
        }
    }
}

#[test]
fn retain_exact_prompt_and_independent_roots() {
    let (v, q, _) = packet(51);
    for (k, x) in [
        ("id", json!("wtn.native.pq-handover.1")),
        ("suite", json!("wtn.native.ml-dsa-65.1")),
        ("sign", json!(true)),
        ("extra", Value::Null),
        ("retry", json!(true)),
        ("authority", json!(["transfer"])),
        ("challenge", json!("")),
    ] {
        let mut altered = q.clone();
        altered[k] = x;
        assert!(preview(&changed(v.clone(), &altered)).is_none(), "{k}");
    }
    for invalid in [
        q.to_string(),
        format!("{q}\r\n"),
        format!("{q}\n{q}\n"),
        format!("{q}\n "),
        format!(" {q}\n"),
        format!(
            "{}\n",
            q.to_string()
                .replace("\"sign\":false", "\"sign\":true,\"sign\":false")
        ),
        " ".repeat(6145),
    ] {
        let mut x = v.clone();
        x[5] = json!(invalid);
        assert!(preview(&x).is_none());
    }
    for i in 0..16 {
        let mut x = v.clone();
        x[4][11][i] = json!("a".repeat(64));
        assert!(preview(&x).is_none());
    }
    for i in 0..6 {
        let mut x = v.clone();
        x[0][i] = json!("b".repeat(64));
        assert!(preview(&x).is_none());
    }
    let mut x = v.clone();
    x[6] = packet(52).0[6].clone();
    assert!(preview(&x).is_none());
    let mut x = v.clone();
    x.as_array_mut().unwrap().push(Value::Null);
    assert!(preview(&x).is_none());
}
