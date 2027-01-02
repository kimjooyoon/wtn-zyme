use super::*;

fn run(a: &mut Agent, input: Value) -> Value {
    let page=a.tool(&json!({"call":"task","args":["run","pq_succession",[input]],"tokens":512,"remaining":2048}));
    assert!(
        page.get("next").is_none() && page.to_string().len() <= 512,
        "{page}"
    );
    let result = &page["data"][0];
    assert_eq!(result["dispatch"], false, "{page}");
    assert_eq!(result["authority"], "none");
    let row = &result["preview"];
    for key in ["sign", "retry", "verified", "ready", "activation", "write"] {
        assert_eq!(row[key], false);
    }
    assert_eq!(row["authority"], json!([]));
    assert_eq!(row.get("current"), Some(&Value::Null));
    row.clone()
}

#[test]
fn read_only_uses_the_same_mandate_after_lost_ack() {
    let mut a = fresh();
    for term in ["pq_succession", "pq-succession"] {
        assert_eq!(
            all(&mut a, json!(["search", term]))[0][1],
            "checkpoint.succession"
        );
    }
    let g = json!([
        "guard",
        "wtn",
        "offers",
        "checkpoint.succession",
        "checkpoint.succession",
        "checked_by",
        "proof/succession/Read.lean",
        "checkpoint.succession",
        "checked_by",
        "tests/capabilities/succession.rs",
        "checkpoint.succession",
        "excludes",
        "retry_uncertain_write"
    ]);
    assert_eq!(all(&mut a, g), [json!([1, 4])]);
    assert_eq!(
        run(&mut a, json!(0))["pointer"],
        "/transition/floor/succession"
    );
    assert_eq!(run(&mut a, json!(1))["suite"], "wtn.native.ml-dsa-87.1");
    assert_eq!(run(&mut a, json!(2))["read"][1], "read");
    assert_eq!(run(&mut a, json!(3))["pins"].as_array().unwrap().len(), 10);
    let pin = "a1".repeat(32);
    let prefix = json!(["wtn-asset", "pq-succession", pin, "first", "read"]);
    let next = run(&mut a, json!([pin, null]));
    assert_eq!(next["prefix"], prefix);
    assert_eq!(next["init"], false);
    assert_eq!(run(&mut a, json!([pin, prefix])), next);
    for pos in 0..5 {
        let mut bad = prefix.clone();
        bad[pos] = json!(["other", "pq-first", &"b".repeat(64), "handover", "init"][pos]);
        assert!(Agent::preview_task(&json!("pq_succession"), &json!([[pin, bad]])).is_err());
    }
    for arg in [
        json!(4),
        json!({"id":"wtn.native.pq-succession.1"}),
        json!([pin, ["wtn-asset", "pq-first", "read"]]),
        json!([pin, true]),
        json!([pin, null, 0]),
        json!(["0".repeat(64), null]),
        json!(["A".repeat(64), null]),
        json!(["a".repeat(63), null]),
    ] {
        assert!(Agent::preview_task(&json!("pq_succession"), &json!([arg])).is_err());
    }
}
