use crate::{BTreeSet, Value, json};

#[rustfmt::skip]
pub(super) fn specs() -> Vec<Value> {
    vec![
        json!({"id":"wtn-zyme#feature_index","needs":["wtn-zyme#source_graph","formal#find"],
            "input":["[live_ids,alias_ids]"],"output":["sorted_distinct_live_ids"],
            "probe":["resolve_aliases_against_pinned_feature_set","limit=bounded_synthetic_decision_only"],"reject":["dangling_alias_or_duplicate_live_id"],
            "metrics":["dangling_features","duplicate_ids"],"sample":[[[3,2,1],[3,3]],[1,2,3]]}),
        json!({"id":"wtn-zyme#feature_delta","needs":["wtn-zyme#feature_index","formal#impact"],
            "input":["[before,after]"],"output":["[added,removed]"],
            "probe":["diff_sorted_ids_in_both_directions","limit=bounded_synthetic_decision_only"],"reject":["missing_tombstone_or_false_addition"],
            "metrics":["duplicate_ids","failed_routes"],"sample":[[[7,8],[3,8]],[[3],[7]]]}),
        json!({"id":"wtn-zyme#gate_review","needs":["wtn-zyme#feature_delta","formal#checks"],
            "input":["[total,verified,stale]"],"output":["largest_complete_decile"],
            "probe":["discard_retracted_proofs_before_threshold","limit=bounded_synthetic_decision_only"],"reject":["partial_step_rounded_up"],
            "metrics":["failed_routes","missing_pins"],"sample":[[540,108,1],10]}),
        json!({"id":"wtn-zyme#market_port","needs":["wtn#market","deals#offer","deals#fee"],
            "input":["[cost,cap,quoted_rev,live_rev]"],"output":["within_bound_and_current"],
            "probe":["compare_quote_at_revision_and_limit_boundaries","limit=bounded_synthetic_decision_only"],"reject":["stale_cost_authorized"],
            "metrics":["outcome_mismatch","rejected_mutations"],"sample":[[20,20,4,5],false]}),
        json!({"id":"wtn-zyme#needs_port","needs":["needs#need","needs#find","needs#gaps"],
            "input":["[required_ids,supplied_ids]"],"output":["uncovered_ids"],
            "probe":["remove_one_required_product_in_shared_bundle","limit=bounded_synthetic_decision_only"],"reject":["incorrectly_complete"],
            "metrics":["outcome_mismatch"],"sample":[[[1,2,3],[3,1]],[2]]}),
        json!({"id":"wtn-zyme#proof_port","needs":["wtn#replay_checks","wtn#version_lineage","deals#proof_index"],
            "input":["[reproduced,passed,environment_ok,retracted]"],"output":["policy_satisfied"],
            "probe":["cross_reproduced_failure_with_environment_and_retraction","limit=bounded_synthetic_decision_only"],"reject":["stale_or_failed_proof_allowed"],
            "metrics":["outcome_mismatch","rejected_mutations"],"sample":[[1,0,1,0],false]}),
        json!({"id":"wtn-zyme#chain_port","needs":["wtn#chain","wtn#finalize","wtn#two_heads"],
            "input":["[old_chain,new_chain,finalized_length]"],"output":["retains_finalized_prefix"],
            "probe":["compare_branches_at_finality_cut","limit=bounded_synthetic_decision_only"],"reject":["invalid_finality_accepted"],
            "metrics":["state_mismatch","rejected_mutations"],"sample":[[[1,2,3],[1,2,4],2],true]}),
        json!({"id":"wtn-zyme#vpn_port","needs":["wtn-vpn#access","wtn-vpn#route","wtn-vpn#quote"],
            "input":["[owner,caller,rights,required,expired]"],"output":["entitled"],
            "probe":["swap_identity_and_expiry_in_no_network_fixture","limit=bounded_synthetic_decision_only"],"reject":["foreign_scope_accepted"],
            "metrics":["outcome_mismatch"],"sample":[[2,2,7,3,0],true]}),
        json!({"id":"wtn-zyme#mdm_port","needs":["wtn-mdm#device","wtn-mdm#verify","wtn-mdm#queue"],
            "input":["[enrolled_device,reply_device,expected_epoch,reply_epoch]"],"output":["ack_matches_scope"],
            "probe":["mix_device_and_queue_revisions_offline","limit=bounded_synthetic_decision_only"],"reject":["unrelated_ack_removes_request"],
            "metrics":["receipt_mismatch"],"sample":[[7,8,3,3],false]}),
        json!({"id":"wtn-zyme#ecosystem_matrix","needs":["wtn#supply","wtn#commit_group","wtn-zyme#restore"],
            "input":["[public_ops,native_cases,zyme_cases]"],"output":["paired_coverage_bp"],
            "probe":["intersect_peer_operations_with_both_case_sets","limit=bounded_synthetic_decision_only"],"reject":["missing_operation_hidden"],
            "metrics":["peer_coverage","instrumented_operations"],"sample":[[[1,2,3,4],[1,2,3],[1,2,4]],5000]}),
        json!({"id":"wtn-zyme#bounded_generation","needs":["wtn-zyme#compile","wtn-zyme#emit_program","wtn-zyme#check_plan"],
            "input":["[capacity,reserved,encoded_instruction_sizes]"],"output":["complete_instruction_count"],
            "probe":["fill_whole_instructions_then_cut_before_overflow","limit=bounded_synthetic_decision_only"],"reject":["partial_instruction_or_over_budget"],
            "metrics":["context_ceiling","unverified_promotions"],"sample":[[256,60,[128,64,8]],2]}),
        json!({"id":"wtn-zyme#proof_reuse","needs":["wtn-zyme#proof_cache","wtn-zyme#prove"],
            "input":["[obligation_ids,proved_ids,invalidated_ids]"],"output":["goals_to_recheck"],
            "probe":["invalidate_changed_premises_then_replay_remaining_derivation","limit=bounded_synthetic_decision_only"],"reject":["stale_subgoal_elided"],
            "metrics":["stale_cache_use","unverified_promotions"],"sample":[[[1,2,3],[1,2],[2]],[2,3]]}),
        json!({"id":"wtn-zyme#candidate_frontier","needs":["wtn-zyme#tune","wtn-zyme#measurements"],
            "input":["[[calls,bytes,errors]...]"],"output":["nondominated_indices"],
            "probe":["pairwise_weak_dominance_with_one_strict_gain","limit=bounded_synthetic_decision_only"],"reject":["dominated_candidate_retained"],
            "metrics":["unpredicted_regressions"],"sample":[[[2,4,0],[3,4,0],[1,5,0]],[0,2]]}),
        json!({"id":"wtn-zyme#feedback_resume","needs":["wtn-zyme#feedback","wtn-zyme#restore","wtn-zyme#claim_review"],
            "input":["[effects_known,verified_prefix,remaining_read,expired]"],"output":["read_or_stop"],
            "probe":["restart_with_unknown_effect_status_and_no_retry","limit=bounded_synthetic_decision_only"],"reject":["automatic_effect_repetition"],
            "metrics":["resumed_duplicates"],"sample":[[0,1,1,0],"stop"]}),
        json!({"id":"wtn-zyme#semantic_dedup","needs":["wtn-zyme#graph","wtn-zyme#prove","wtn-zyme#claim_scope"],
            "input":["[proved_equal,same_scope,same_effect,same_subject]"],"output":["share_allowed"],
            "probe":["differ_one_binding_while_keeping_body_equal","limit=bounded_synthetic_decision_only"],"reject":["cross_scope_alias"],
            "metrics":["stale_cache_use","unverified_promotions"],"sample":[[1,0,1,1],false]}),
        json!({"id":"wtn-zyme#policy_rollback","needs":["wtn-zyme#activate","wtn-zyme#restore","wtn-zyme#claim_profile"],
            "input":["[regressed,parent_valid,inflight_unknown]"],"output":["keep_or_hold_or_revert"],
            "probe":["invalidate_fallback_while_request_in_flight","limit=bounded_synthetic_decision_only"],"reject":["revert_with_unresolved_effect"],
            "metrics":["unpredicted_regressions","resumed_duplicates"],"sample":[[1,1,0],"revert"]}),
    ]
}

fn ids(v: &Value) -> Option<Vec<u64>> {
    let items = v.as_array()?;
    if items.len() > 256 {
        return None;
    }
    items.iter().map(Value::as_u64).collect()
}

fn unique(v: &Value) -> Option<BTreeSet<u64>> {
    let a = ids(v)?;
    let s: BTreeSet<_> = a.iter().copied().collect();
    (s.len() == a.len()).then_some(s)
}

fn flags<const N: usize>(v: &Value) -> Option<[bool; N]> {
    let a: [u64; N] = ids(v)?.try_into().ok()?;
    a.iter().all(|&n| n <= 1).then_some(a.map(|n| n == 1))
}

fn expected(key: &str, v: &Value) -> Option<Value> {
    let p = v.as_array()?.as_slice();
    Some(match (key.strip_prefix("wtn-zyme#")?, p) {
        ("feature_index", [live, aliases]) => {
            let current = unique(live)?;
            if !ids(aliases)?.iter().all(|x| current.contains(x)) {
                return None;
            }
            json!(current)
        }
        ("feature_delta", [before, after]) => {
            let (a, b) = (unique(before)?, unique(after)?);
            json!([&b - &a, &a - &b])
        }
        ("gate_review", _) => {
            let [total, done, stale]: [u64; 3] = ids(v)?.try_into().ok()?;
            if done > total {
                return None;
            }
            json!(
                done.checked_sub(stale)?
                    .checked_mul(10)?
                    .checked_div(total)?
                    * 10
            )
        }
        ("market_port", _) => {
            let [cost, cap, a, b]: [u64; 4] = ids(v)?.try_into().ok()?;
            json!(cost <= cap && a == b)
        }
        ("needs_port", [need, supplied]) => json!(&unique(need)? - &unique(supplied)?),
        ("proof_port", _) => {
            let [reproduced, passed, env, retracted] = flags(v)?;
            json!(reproduced && passed && env && !retracted)
        }
        ("chain_port", [a, b, n]) => {
            let (a, b, n) = (ids(a)?, ids(b)?, usize::try_from(n.as_u64()?).ok()?);
            json!(b.starts_with(a.get(..n)?))
        }
        ("vpn_port", _) => {
            let [owner, caller, have, need, expired]: [u64; 5] = ids(v)?.try_into().ok()?;
            if owner == 0 || need == 0 || expired > 1 {
                return None;
            }
            json!(owner == caller && have & need == need && expired == 0)
        }
        ("mdm_port", _) => {
            let [owner, caller, live, ack]: [u64; 4] = ids(v)?.try_into().ok()?;
            json!(owner != 0 && owner == caller && live == ack)
        }
        ("ecosystem_matrix", [ops, native, port]) => {
            let ops = unique(ops)?;
            let both = &unique(native)? & &unique(port)?;
            json!((ops.intersection(&both).count() * 10000).checked_div(ops.len())?)
        }
        ("bounded_generation", [cap, reserve, sizes]) => {
            let mut room = cap.as_u64()?.checked_sub(reserve.as_u64()?)?;
            let sizes = ids(sizes)?;
            if room > 4096 || sizes.contains(&0) {
                return None;
            }
            json!(
                sizes
                    .iter()
                    .take_while(|&&n| {
                        if n > room {
                            return false;
                        }
                        room -= n;
                        true
                    })
                    .count()
            )
        }
        ("proof_reuse", [ops, proved, invalid]) => {
            json!(&unique(ops)? - &(&unique(proved)? - &unique(invalid)?))
        }
        ("candidate_frontier", rows) if !rows.is_empty() && rows.len() <= 128 => {
            let costs: Vec<[u64; 3]> = rows
                .iter()
                .map(|r| ids(r)?.try_into().ok())
                .collect::<Option<_>>()?;
            json!(
                costs
                    .iter()
                    .enumerate()
                    .filter_map(|(i, a)| {
                        (!costs
                            .iter()
                            .any(|b| a != b && b.iter().zip(a).all(|(x, y)| x <= y)))
                        .then_some(i)
                    })
                    .collect::<Vec<_>>()
            )
        }
        ("feedback_resume", _) => {
            let [known, verified, read, expired] = flags(v)?;
            json!(if known && verified && read && !expired {
                "read"
            } else {
                "stop"
            })
        }
        ("semantic_dedup", _) => json!(flags::<4>(v)? == [true; 4]),
        ("policy_rollback", _) => {
            let [regressed, valid, unknown] = flags(v)?;
            json!(if unknown || (regressed && !valid) {
                "hold"
            } else if regressed {
                "revert"
            } else {
                "keep"
            })
        }
        _ => return None,
    })
}

pub(super) fn validate(id: &str, sample: &Value) -> bool {
    matches!(sample.as_array().map(Vec::as_slice),Some([input,out]) if expected(id,input).as_ref()==Some(out))
}

#[test]
fn negative_controls() {
    for spec in specs() {
        let id = spec["id"].as_str().unwrap();
        let sample = &spec["sample"];
        assert!(validate(id, sample), "{id}");
        assert!(!validate(id, &json!([sample[0], null])));
    }
    for mask in 0..16 {
        let flags = [1, 2, 4, 8].map(|n| u8::from(mask & n != 0));
        for (name, valid) in [("semantic_dedup", 15), ("proof_port", 7)] {
            assert_eq!(
                validate(&format!("wtn-zyme#{name}"), &json!([flags, true])),
                mask == valid
            );
        }
    }
}
