use super::*;

#[test]
fn retained_checkpoint_routes_only_to_a_fresh_read() {
    let mut agent = fresh();
    for term in ["pq_rekey", "pq-rekey", "same_images"] {
        let hits = all(&mut agent, json!(["search", term]));
        assert_eq!(hits[0][1], "checkpoint.rekey");
    }
    let guard = json!([
        "guard",
        "wtn",
        "offers",
        "checkpoint.rekey",
        "checkpoint.rekey",
        "uses",
        "checkpoint.floor",
        "checkpoint.rekey",
        "uses",
        "checkpoint.observe",
        "checkpoint.rekey",
        "checked_by",
        "tests/capabilities/rekey.rs",
        "checkpoint.rekey",
        "excludes",
        "retry_uncertain_write"
    ]);
    assert_eq!(all(&mut agent, guard), [json!([1, 5])]);
    for mode in 0..4 {
        let call =
            json!({"call":"task","args":["run","pq_rekey",[mode]],"tokens":512,"remaining":2048});
        let page = agent.tool(&call);
        assert!(
            page.get("next").is_none() && page.to_string().len() <= 512,
            "{page}"
        );
        let result = &page["data"][0];
        assert_eq!(result["authority"], "none");
        assert_eq!(result["dispatch"], false);
        let row = &result["preview"];
        for key in ["activation", "ready", "retry", "sign", "verified", "write"] {
            assert_eq!(row[key], false);
        }
        assert_eq!(row["authority"], json!([]));
        assert_eq!(row.get("current"), Some(&Value::Null));
        match mode {
            0 => {
                assert_eq!(row["pointer"], "/transition/floor/observe/rekey");
                assert_eq!(row["wtn"], "abbf873084da585d46ea3f329dd47133e9c3e351");
            }
            1 => {
                assert_eq!(
                    row["pins"],
                    json!([
                        "previous_trust",
                        "previous_checkpoint",
                        "checkpoint_trust",
                        "release_trust",
                        "latest_checkpoint",
                        "reviewed_images",
                        "previous_state",
                        "plan"
                    ])
                );
                assert_eq!(row["candidate_as_pin"], false);
            }
            2 => {
                assert_eq!(row["argv"][2], "read");
                assert_eq!(row["each_read"], "new_challenge");
                assert_eq!(row["reuse_reply"], false);
                assert_eq!(row["repeat_advance"], false);
            }
            _ => {
                assert_eq!(row["pq-floor read"], "local_only");
                assert_eq!(row["suite"], "wtn.native.ml-dsa-87.1");
                assert_eq!(row["lost_quorum"], "hold");
                assert_eq!(
                    row["next_release"],
                    "replacement_checkpoint_and_distinct_images"
                );
            }
        }
    }
    for args in [
        json!([]),
        json!([4]),
        json!([true]),
        json!(["advance"]),
        json!([1, 2]),
        json!([{"id":"wtn.native.pq-rekey.1","verified":true}]),
        json!([{"algorithm":"ML-DSA-65"}]),
    ] {
        assert!(Agent::preview_task(&json!("pq_rekey"), &args).is_err());
    }
}
