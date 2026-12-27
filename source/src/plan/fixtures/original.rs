use crate::{Result, hash};
use serde_json::{Value, json};

const WTN: &str = "4e875cb4ef1741f14185996226fefd904d8a6b41";
const ORIGINAL: &str = "fae3acae44ecbdabae3c77b4d8bbd455a59404a0bda51de5753dd1eea36f670c";

fn edges(original: &Value) -> Result<Vec<Value>> {
    #[rustfmt::skip]
    let links = [
        ("reply_mode_negotiation", "body_mode",
            json!({"read_plan_sent":2,"local_original_required":2}),
            "read_only_no_peer_without_original"),
        ("order_request_binding", "body_bind",
            json!({"reads_claims_plans_sent":4,"local_stale_shape":4,"local_offset_shape":4}),
            "one_approved_page_no_offset_in_rpc"),
        ("fragment_hex_decoder", "body_decode",
            json!({"read_hex_split_locally":4}),
            "c08000_only_nibble_cuts_0_1_4"),
        ("approved_body_comparison", "body_compare",
            json!({"original_replies":108,"display_replies":36,"crossed_bin_text":8}),
            "six_orders_three_host_roles"),
        ("content_review_router", "body_review",
            json!({"read_text_auto":4,"derived_decode_auto":4,"derived_assemble_text":4}),
            "literal_ff_and_c08000_only"),
        ("approval_mismatch_locator", "body_changes",
            json!({"reads_with_local_bin_digest_flip":6}),
            "one_chunk_per_order_no_wtn_body_change"),
        ("bounded_body_assembly", "body_assemble",
            json!({"read_hex_sliced_locally":4}),
            "c08000_only_byte_cuts_0_2_no_4096_assembly"),
        ("denied_body_diagnostics", "body_denials",
            json!({"read_refusal_batches":4,"reads_withheld_batches":4}),
            "missing_scope_only_no_mismatch"),
        ("claim_body_join", "body_claims",
            json!({"claims_with_prior_read_comparisons":6}),
            "paid_include_text_true_only"),
        ("least_cost_body_route", "body_route",
            json!({"visible_reply_costs":66,"withheld_reply_costs":42,"crossed_bin_text":8}),
            "singleton_structured_content_bytes_only_108_choices_not_384"),
    ];
    let mut edges = Vec::new();
    for (leaf, op, jobs, limit) in links {
        let count = jobs
            .as_object()
            .ok_or("octets_jobs")?
            .values()
            .map(|n| n.as_u64().unwrap())
            .sum::<u64>();
        if original["ops"][op] != count {
            return Err("octets_op_count".into());
        }
        edges.push(json!({
            "id":format!("wtn-zyme#delivery_octets.{leaf}"),"op":op,
            "zyme_calls":count,"jobs":jobs,"limit":limit
        }));
    }
    Ok(edges)
}

fn unsupported() -> Value {
    let mut rows = Value::Object(Default::default());
    for (family, missing) in [
        (
            "grant_snapshot",
            [
                ("host_identity_binding", "reader_scope"),
                ("party_read_batch", "reader_parties"),
                ("named_input_path", "reader_inputs"),
                ("live_grant_query_plan", "reader_recheck"),
                ("dual_revision_intersection", "reader_delta"),
                ("revocation_reply_barrier", "reader_seal"),
                ("actor_change_invalidation", "reader_reset"),
                ("order_alias_isolation", "reader_slots"),
                ("dispute_evidence_bundle", "reader_review"),
                ("read_effect_ceiling", "reader_effects"),
            ],
        ),
        (
            "evidence_recheck",
            [
                ("evidence_subject_lookup", "proof_subject"),
                ("exact_proof_shortcut", "proof_shortcut"),
                ("predicate_authority_gate", "proof_gate"),
                ("evidence_scope_memo", "proof_memo"),
                ("evidence_fetch_batch", "proof_fetch"),
                ("byte_budget_partition", "proof_bytes"),
                ("raw_digest_comparison", "proof_digest"),
                ("text_rule_admission", "proof_text"),
                ("rule_work_estimate", "proof_work"),
                ("pending_evidence_resume", "proof_resume"),
            ],
        ),
    ] {
        for (leaf, op) in missing {
            rows[format!("wtn-zyme#{family}.{leaf}")] =
                json!({"op":op,"reason":"no_paired_wtn_job"});
        }
    }
    rows
}

pub(super) fn map(original: &Value) -> Result<Value> {
    if original["source"] != WTN || hash(&serde_json::to_vec(original)?) != ORIGINAL {
        return Err("original_wtn_pin".into());
    }
    let links = edges(original)?;
    Ok(json!({
        "v":1,"source":WTN,"sha256":original["sha256"],
        "scope":"wtn_mcp_requests_and_replies","preview_oracle":"source/src/native/octets.rs",
        "protocols":original["protocols"],"actors":["p","maker","anonymous"],
        "sessions":original["sessions"],"cases":original["cases"],
        "visible":original["visible"],"withheld":original["withheld"],
        "limit4096":original["limit4096"],"wtn_calls":original["wtn_calls"],
        "stale_rejected":original["stale_rejected"],"zyme_calls":original["zyme_calls"],
        "shape_rejected":original["shape_rejected"],"edges":links,"unsupported":unsupported(),
        "authority":"none","dispatch":false,"promote":false
    }))
}

#[test]
fn original_is_pinned_and_scoped() {
    let bulk: Value = serde_json::from_str(include_str!("../../../../ci/bulk.json")).unwrap();
    let original = &bulk["original"];
    let view = map(original).unwrap();
    let edges = view["edges"].as_array().unwrap();
    assert_eq!(edges.len(), 10);
    assert_eq!(view["unsupported"].as_object().unwrap().len(), 20);
    assert_eq!(
        edges
            .iter()
            .map(|e| e["zyme_calls"].as_u64().unwrap())
            .sum::<u64>(),
        324
    );
    for key in ["source", "sha256", "ops", "wtn_calls", "dispatch", "append"] {
        let mut changed = original.clone();
        changed.as_object_mut().unwrap().remove(key);
        assert!(map(&changed).is_err());
    }
    let mut changed = original.clone();
    changed["ops"]["body_mode"] = json!(5);
    changed["ops"]["body_decode"] = json!(3);
    assert!(map(&changed).is_err());
}
