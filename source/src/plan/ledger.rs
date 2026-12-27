use crate::{Value, json};
use std::collections::BTreeMap;

pub(super) fn specs() -> Vec<Value> {
    let mut rows = vec![
        json!({"id":"wtn-zyme#delivery_octets","needs":["wtn#read","wtn#reads","wtn#claims","deals#input_evidence"],
            "input":["lower_hex","host_scope","order_id+original_offset"],"output":["[octets,size,is_utf8]","original_digest_or_withheld"],
            "probe":["2_protocols*3_methods*4_roles*16_vectors","compare_ff_vs_6666+utf8+escapes+4096B_by_offset","limit=1..4096B_no_transport_or_raw_ledger_access"],
            "reject":["lossy_display_conversion","digest_or_length_mismatch","literal_on_denial"],
            "metrics":["octets_roundtrip","protocols","max_delivery_bytes","leaked_literals"],"sample":["ff",[[255],1,false]]}),
        json!({"id":"wtn-zyme#delivery_index","needs":["wtn#reads","wtn#claims","wtn-zyme#feature_index"],
            "input":["[same_text,budget,[[offset,hex,visible]...]]"],"output":["[page_local_items,compact_bytes]","next_index"],
            "probe":["permute_hidden_first+aliases+different_offsets","measure_escaped_items_at_limit_and_limit-1","limit=one_page_1..256_hex_items_null_denials"],
            "reject":["hidden_or_cross_page_reference","wrong_first_visible_index","oversize_or_stalled_page"],
            "metrics":["leaked_literals","page_overruns"],
            "sample":[[true,20,[[1,"ff",false],[2,"ff",true],[3,"6666",true],[4,"ff",true]]],[[null,"ff","6666",1],20]]}),
        json!({"id":"wtn-zyme#grant_snapshot","needs":["wtn#read","wtn#reads","wtn#claims"],
            "input":["[host,payer,maker,named_at_pin,named_now]","0_no_identity"],"output":["[read,write]","unchanged_pin"],
            "probe":["revoke_or_add_named_grant_after_pin","swap_actor_and_reuse_offset_across_orders","limit=one_order_host_ids_assumed"],
            "reject":["caller_supplied_identity","revoked_or_future_grant","implicit_write_or_read_on_alias"],
            "metrics":["stale_grants","leaked_literals","unauthorized_actions"],"sample":[[4,1,2,4,0],[false,false]]}),
        json!({"id":"wtn-zyme#coverage_quote","needs":["wtn#simulate","deals#input_evidence","wtn#claims"],
            "input":["[[reuse_cost,make_cost,unit],[[class,net_earned]...]]","0_held_or_excluded_or_pending_1_covered_2_new"],
            "output":["[reuse_margin,make_margin,gain,pending_credit]","proof_sets_by_revision"],
            "probe":["compare_WTN_simulate_after_dedup","vary_open_loss+largest_payer+held+pending+negative_gain","limit=1..256_distinct_orders_no_probability_model"],
            "reject":["held_or_pending_credited","double_charge","wrong_signed_margin","read_outside_scope"],
            "metrics":["wrong_margins","pending_earned","unauthorized_actions"],"sample":[[[2,8,1],[[1,5],[0,30],[2,4]]],[2,-3,-5,0]]}),
        json!({"id":"wtn-zyme#evidence_recheck","needs":["deals#input_evidence","wtn#read","wtn#simulate"],
            "input":["[paid,has_offset,source_proof,required_proof,may_read,has_budget,matches]"],"output":["[decision,reads]"],
            "probe":["count_reads_by_offset_and_predicate","revoke_before_cache_hit+exhaust_budget+invalid_utf8","limit=cold_lookup_predicate_result_assumed"],
            "reject":["read_on_identical_paid_proof","unauthorized_cache_hit","pending_counted_as_evidence"],
            "metrics":["identical_proof_reads","pending_earned","unauthorized_actions"],"sample":[[1,1,7,7,0,0,0],["paid",0]]}),
        json!({"id":"wtn-zyme#fund_eligibility","needs":["wtn#fund","wtn#reserve_fund","wtn-zyme#grant_snapshot"],
            "input":["[[state,designated,target,orders,counted],payer_filter_input]","0_open_1_reserved_2_closed_3_ended","0_unrestricted_maker"],
            "output":["eligible_or_refusal_code","no_write"],
            "probe":["cross_phase+maker_restriction+target_edges+request_reuse","compare_WTN_check_and_reserve_on_disposable_copies","limit=fresh_request_with_frozen_totals_after_reservation"],
            "reject":["wrong_refusal_precedence","stale_or_partial_detail","active_self_funded_reservation"],
            "metrics":["fund_cases","eligibility_mismatch","wrong_amount"],"sample":[[[0,0,57,1,57],[7,[[[[1,7,1,60,40]],0]]]],"maker_refused"]}),
        json!({"id":"wtn-zyme#payer_filter","needs":["wtn#fund","wtn#reserve_fund","wtn-zyme#grant_snapshot"],
            "input":["[actor,[[rows,next_id_or_zero]...]]","row=[id,payer,funding_bit,earned,free]","strictly_increasing_ids"],
            "output":["[role,active_orders,counted]","role=active|left|absent"],
            "probe":["issue=wtn#146","active+left+absent+mixed_on_first_or_last_page","count_candidate_calls_and_bytes_against_full_scan","limit=16_pages_of_1..64_rows_no_io_measurement"],
            "reject":["active_payer_missed","left_only_payer_blocked","duplicate_or_missing_page","budget_overrun"],
            "metrics":["fund_cases","eligibility_mismatch","detail_roundtrips","candidate_input_max"],
            "sample":[[7,[[[[1,7,0,0,0]],2],[[[2,9,1,60,1]],0]]],["left",1,57]]}),
        json!({"id":"wtn-zyme#settlement_quote","needs":["wtn#fund","wtn#approved_route","wtn-zyme#coverage_quote"],
            "input":["[[free,earned]...]","reviewed_costs_and_reserve"],"output":["[counted,net_free,net_earned,fee]","remaining_after_reserve"],
            "probe":["compare_before_and_after_free_expiry","round_fee_per_order_at_19_20_21","verify_funding_limits","limit=1..256_rewards_no_approval"],
            "reject":["free_in_target","fee_on_aggregate","changed_terms_or_unfunded_approval"],
            "metrics":["wrong_amount","eligibility_mismatch","candidate_input_max"],"sample":[[[10,60],[0,21]],[76,6,79,6]]}),
        json!({"id":"wtn-zyme#recovery_step","needs":["wtn#reconcile","wtn#purchase_receipts","wtn#approved_route"],
            "input":["[[buyer,rev],terms,receipts]","term=[id,payer,maker,proof,gross]","receipt=[rev,id,payer,maker,proof,gross,paid]"],
            "output":["[payment,retry,writes]","payment=paid|not_paid|unknown"],
            "probe":["interrupt_before_and_after_commit","compare_distinct_terms_at_one_revision","diff_bytes_after_restart","limit=1..256_orders_no_digest_or_durability_check"],
            "reject":["retry_on_uncertainty","partial_or_foreign_rows_as_paid","second_payment","replay_mutation"],
            "metrics":["uncertain_retry","repeated_payment","replay_ledger_diff","wrong_amount"],
            "sample":[[[2,9],[[1,2,3,4,60]],[[9,1,2,3,4,60,1]]],["paid",false,0]]}),
        json!({"id":"wtn-zyme#consumption_check","needs":["wtn#purchase_receipts","wtn#reconcile","wtn-zyme#evidence_recheck"],
            "input":["[paid_binding,use_binding_or_null]","binding=[order,content,consumer,revision]"],"output":["[used,grant]"],
            "probe":["remove_or_swap_use_event_after_payment","replay_receipt_for_different_consumer","limit=host_event_authenticity_assumed"],
            "reject":["paid_implies_used","receipt_implies_read_access","foreign_or_stale_event"],
            "metrics":["paid_as_used","implicit_grants"],"sample":[[[1,2,3,4],null],[false,false]]}),
        json!({"id":"wtn-zyme#ledger_refinement","needs":["wtn-zyme#revision_cas","deals#committed","deals#replay_ledger_round"],
            "input":["[state,[op,pin,amount]]","state=[revision,balance,last_debit]","0_read_1_debit_2_replay_last"],
            "output":["[accepted,state]","coverage_by_effect"],
            "probe":["enumerate_typed_read_write_domains","induct_over_prefixes_and_compare_serial_native_replay","limit=single_account_no_inductive_proof"],
            "reject":["missing_transition","wrong_commitment","rejected_mutation","replay_charged_twice"],
            "metrics":["read_coverage","write_coverage","rejected_state_changes"],"sample":[[[2,9,0],[1,2,5]],[true,[3,4,5]]]}),
        json!({"id":"wtn-zyme#effect_proof","needs":["wtn-zyme#grant_snapshot","wtn-zyme#revision_cas","deals#committed"],
            "input":["[op,solved_mask,assumptions,holes]","bits=scope_1+revision_2+frame_4+balance_8+replay_16"],"output":["[required_mask,valid]"],
            "probe":["independent_check_each_effect","remove_guard+forge_discharge+inject_hole","measure_checker_peak","limit=masks_only_no_proof_term_checker"],
            "reject":["unchecked_assumption","missing_or_extra_obligation","invalid_proof_accepted","peak_exceeded"],
            "metrics":["unchecked_assumptions","proof_holes","invalid_proof_accept","checker_peak"],"sample":[[1,15,0,0],[15,true]]}),
        json!({"id":"wtn-zyme#byte_conservation","needs":["wtn-zyme#delivery_octets","lines#log_batch","deals#replay_ledger_round"],
            "input":["[before_hex,batch_hex,consumed,commit]","replayed_bytes"],"output":["after_hex","first_difference"],
            "probe":["compare_every_prefix_and_suffix","truncate_or_duplicate_last_record","flip_reject_to_commit","limit=single_append_up_to_4096B_per_field_no_crash_simulation"],
            "reject":["unconsumed_suffix","changed_rejected_prefix","lost_or_duplicated_octet"],
            "metrics":["conservation_errors","rejected_state_changes","accepted_mutants"],"sample":[["ff","6666",2,true],"ff6666"]}),
        json!({"id":"wtn-zyme#translation_witness","needs":["wtn-zyme#revision_cas","deals#replay_ledger_round","lines#log_batch"],
            "input":["[state,[op,pin,amount],wire_hex]","wire=op_u8+pin_u16le+amount_u16le"],"output":["[accepted,state]","mutant_counterexample"],
            "probe":["decode_all_bytes_independently","mutate_opcode+argument+guard+result+trailing_byte","limit=ledger_refinement_step_no_native_compilation"],
            "reject":["native_mismatch","ignored_operand","accepted_mutant","invalid_witness"],
            "metrics":["read_coverage","write_coverage","invalid_proof_accept","accepted_mutants"],
            "sample":[[[2,9,0],[1,2,5],"0102000500"],[true,[3,4,5]]]}),
        json!({"id":"wtn-zyme#proof_cache","needs":["wtn-zyme#revision_cas","wtn-zyme#grant_snapshot","wtn-zyme#evidence_recheck"],
            "input":["[old_key,new_key,verified,authorized]","key=[goal,revision,axioms,checker,scope,witness]"],"output":["hit","invalidation_reason"],
            "probe":["change_one_key_component_per_lookup","revoke_grant_before_hit","compare_cold_verdict","limit=positive_ids_no_hash_authentication"],
            "reject":["stale_or_cross_scope_hit","reuse_unchecked_proof","changed_axiom_ignored"],
            "metrics":["stale_proof_hits","invalid_proof_accept","unchecked_assumptions"],"sample":[[[1,2,3,4,5,6],[1,2,7,4,5,6],true,true],false]}),
    ];
    for rule in &mut rows {
        let probes = rule["probe"].as_array_mut().unwrap();
        probes.extend([
            json!("sample=synthetic_only"),
            json!("format=[input,observed]"),
            json!("input_integer_max=1000000000_except_offset"),
        ]);
        debug_assert!(validate(rule["id"].as_str().unwrap(), &rule["sample"]));
    }
    rows
}

fn row<const N: usize>(v: &Value) -> Option<&[Value; N]> {
    v.as_array()?.as_slice().try_into().ok()
}

fn list(v: &Value, max: usize) -> Option<&[Value]> {
    let rows = v.as_array()?;
    (1..=max).contains(&rows.len()).then_some(rows)
}

fn nums<const N: usize>(v: &Value) -> Option<[u64; N]> {
    let mut result = [0; N];
    for (out, value) in result.iter_mut().zip(row::<N>(v)?) {
        *out = value.as_u64().filter(|n| *n <= 1_000_000_000)?;
    }
    Some(result)
}

fn octets(v: &Value) -> Option<Vec<u8>> {
    let s = v.as_str()?.as_bytes();
    if !(2..=8192).contains(&s.len()) || !s.len().is_multiple_of(2) {
        return None;
    }
    let digit = |c| b"0123456789abcdef".iter().position(|&d| d == c);
    let pair = |p: &[u8; 2]| Some((16 * digit(p[0])? + digit(p[1])?) as u8);
    s.as_chunks::<2>().0.iter().map(pair).collect()
}

fn page(v: &Value) -> Option<Value> {
    let [same, budget, rows] = row(v)?;
    let (same, mut items) = (same.as_bool()?, Vec::new());
    let (mut first, mut seen) = (BTreeMap::new(), BTreeMap::new());
    for item in list(rows, 256)? {
        let [at, raw, visible] = row(item)?;
        let (at, hex) = (at.as_u64()?, raw.as_str()?);
        octets(raw)?;
        if seen.insert(at, hex).is_some_and(|old| old != hex) {
            return None;
        }
        let mut value = Value::Null;
        if visible.as_bool()? {
            let key = (if same { 0 } else { at }, hex);
            value = first.get(&key).map_or_else(|| raw.clone(), |i| json!(i));
            first.entry(key).or_insert(items.len());
        }
        items.push(value);
    }
    let size = serde_json::to_vec(&items).ok()?.len() as u64;
    (size..=1_048_576)
        .contains(&budget.as_u64()?)
        .then(|| json!([items, size]))
}

fn funding(v: &Value) -> Option<(u64, &'static str, u64, u64)> {
    let [actor, pages] = row(v)?;
    let actor = actor.as_u64().filter(|a| (1..=1_000_000_000).contains(a))?;
    let (mut last, mut next, mut role, mut count, mut sum) = (0, 0, 0, 0, 0);
    for (p, page) in list(pages, 16)?.iter().enumerate() {
        let [rows, cursor] = row(page)?;
        for (i, offer) in list(rows, 64)?.iter().enumerate() {
            let [id, payer, active, earned, free] = nums(offer)?;
            let invalid = payer == 0
                || active > 1
                || (active == 1 && earned < 2)
                || free + earned > 1_000_000_000;
            if invalid || id <= last || (p > 0 && i == 0 && id != next) {
                return None;
            }
            if actor == payer {
                role = role.max(1 + active);
            }
            count += active;
            sum += active * (earned - earned.div_ceil(20));
            last = id;
        }
        next = cursor.as_u64()?;
    }
    let role = ["absent", "left", "active"][role as usize];
    (next == 0).then_some((actor, role, count, sum))
}

fn payment(v: &Value) -> Option<Value> {
    let [scope, terms, receipts] = row(v)?;
    let [buyer, rev] = nums(scope)?;
    let mut due = BTreeMap::new();
    for term in list(terms, 256)? {
        let [id, payer, maker, proof, amount] = nums(term)?;
        let bad = [id, buyer, maker, amount].contains(&0) || payer != buyer || maker == payer;
        if bad || due.insert(id, [payer, maker, proof, amount]).is_some() {
            return None;
        }
    }
    let (mut valid, mut paid) = (true, true);
    for receipt in receipts.as_array().filter(|r| r.len() <= 256)? {
        let [pin, id, payer, maker, proof, amount, yes] = nums(receipt)?;
        if yes > 1 {
            return None;
        }
        valid &= rev == pin && due.remove(&id) == Some([payer, maker, proof, amount]);
        paid &= yes == 1;
    }
    let status = match (valid && due.is_empty(), paid) {
        (false, _) => "unknown",
        (_, true) => "paid",
        _ => "not_paid",
    };
    Some(json!([status, false, 0]))
}

fn step(state: &Value, command: &Value, wire: Option<&Value>) -> Option<Value> {
    let [rev, balance, last] = nums(state)?;
    let [op, pin, amount] = nums(command)?;
    if let Some(wire) = wire {
        let [code, a, b, c, d]: [u8; 5] = octets(wire)?.try_into().ok()?;
        let word = |x, y| u64::from(u16::from_le_bytes([x, y]));
        if [op, pin, amount] != [code.into(), word(a, b), word(c, d)] {
            return None;
        }
    }
    let ok = match op {
        0 if amount == 0 => pin == rev,
        1 if amount > 0 => pin == rev && amount <= balance,
        2 if amount > 0 => pin + 1 == rev && amount == last,
        _ => return None,
    };
    let after = if op == 1 && ok {
        [rev + 1, balance - amount, amount]
    } else {
        [rev, balance, last]
    };
    Some(json!([ok, after]))
}

fn expected(id: &str, v: &Value) -> Option<Value> {
    Some(match id.strip_prefix("wtn-zyme#")? {
        "delivery_octets" => {
            let bytes = octets(v)?;
            json!([bytes, bytes.len(), std::str::from_utf8(&bytes).is_ok()])
        }
        "delivery_index" => page(v)?,
        "grant_snapshot" => {
            let [actor, payer, maker, pin, now] = nums(v)?;
            if payer == 0 || maker == 0 || maker == payer {
                return None;
            }
            let named = actor != 0 && actor == pin && actor == now;
            json!([actor == payer || actor == maker || named, false])
        }
        "coverage_quote" => {
            let [cost, rows] = row(v)?;
            let [reuse, make, unit] = nums(cost)?.map(|n| n as i64);
            let (mut covered, mut gain) = (None, -make);
            for entry in list(rows, 256)? {
                let [class, earned] = nums(entry)?;
                let net = earned as i64 - unit;
                match class {
                    0 => (),
                    1 => *covered.get_or_insert(-reuse) += net,
                    2 => gain += net,
                    _ => return None,
                }
            }
            let margin = covered.unwrap_or(0);
            json!([margin, margin + gain, gain, 0])
        }
        "evidence_recheck" => {
            let [paid, at, source, required, grant, room, pass] = nums(v)?;
            if required == 0 || [paid, at, grant, room, pass].iter().any(|&b| b > 1) {
                return None;
            }
            match (paid, at, source == required, grant, room, pass) {
                (1, 1, true, _, _, _) => json!(["paid", 0]),
                (1, 1, false, 1, 1, 1) => json!(["matched", 1]),
                (1, 1, false, 1, 1, 0) => json!(["mismatch", 1]),
                _ => json!(["pending", 0]),
            }
        }
        "fund_eligibility" => {
            let [terms, orders] = row(v)?;
            let [state, maker, target, declared, counted] = nums(terms)?;
            let (actor, role, n, sum) = funding(orders)?;
            if target == 0 || state != 0 && n != 0 {
                return None;
            }
            json!(match state {
                1 | 3 if declared > 0 && counted >= target => "fund_reserved",
                _ if (declared, counted) != (n, sum) => return None,
                2 => "fund_closed",
                0 if maker != 0 && maker != actor => "maker_refused",
                0 if sum < target => "below_target",
                0 if role == "active" => "maker_refused",
                0 => "eligible",
                _ => return None,
            })
        }
        "payer_filter" => {
            let (_, role, count, sum) = funding(v)?;
            json!([role, count, sum])
        }
        "settlement_quote" => {
            let (mut counted, mut free, mut earned, mut fees) = (0, 0, 0, 0);
            for reward in list(v, 256)? {
                let [f, e] = nums(reward)?;
                if !(1..=1_000_000_000).contains(&(f + e)) {
                    return None;
                }
                let fee = (f + e).div_ceil(20);
                counted += e - e.div_ceil(20);
                free += f.saturating_sub(fee);
                earned += e - fee.saturating_sub(f);
                fees += fee;
            }
            json!([counted, free, earned, fees])
        }
        "recovery_step" => payment(v)?,
        "consumption_check" => {
            let [paid, used] = row(v)?;
            let binding = nums::<4>(paid)?;
            if binding.contains(&0) {
                return None;
            }
            let seen = !used.is_null() && nums::<4>(used)? == binding;
            json!([seen, false])
        }
        "ledger_refinement" => {
            let [s, c] = row(v)?;
            step(s, c, None)?
        }
        "effect_proof" => {
            let [op, solved, assumptions, holes] = nums(v)?;
            let mask = *[7, 15, 31].get(op as usize)?;
            json!([mask, solved == mask && assumptions == 0 && holes == 0])
        }
        "byte_conservation" => {
            let [before, batch, consumed, commit] = row(v)?;
            if before != "" {
                octets(before)?;
            }
            let size = octets(batch)?.len() as u64;
            let (used, ok) = (consumed.as_u64()?, commit.as_bool()?);
            if used > size || (ok && size != used) {
                return None;
            }
            let suffix = if ok { batch.as_str()? } else { "" };
            json!(format!("{}{suffix}", before.as_str()?))
        }
        "translation_witness" => {
            let [s, c, w] = row(v)?;
            step(s, c, Some(w))?
        }
        "proof_cache" => {
            let [old, new, verified, authorized] = row(v)?;
            let (a, b) = (nums::<6>(old)?, nums::<6>(new)?);
            if a.contains(&0) || b.contains(&0) {
                return None;
            }
            let (checked, allowed) = (verified.as_bool()?, authorized.as_bool()?);
            json!(checked && allowed && a == b)
        }
        _ => return None,
    })
}

pub(super) fn validate(id: &str, sample: &Value) -> bool {
    matches!(row(sample), Some([v, out]) if expected(id, v).as_ref() == Some(out))
}

#[test]
fn synthetic_controls() {
    for spec in specs() {
        let id = spec["id"].as_str().unwrap();
        let sample = &spec["sample"];
        assert!(validate(id, sample), "{id}");
        assert!(!validate(id, &json!([sample[0], null])), "{id}");
    }
    let display = json!(["ff", [[102, 102], 2, true]]);
    let missing = json!([[[2, 9], [[1, 2, 3, 4, 60]], []], ["paid", false, 0]]);
    assert!(!validate("wtn-zyme#delivery_octets", &display));
    assert!(!validate("wtn-zyme#recovery_step", &missing));
}

#[test]
fn payer_roles() {
    let filter = "wtn-zyme#payer_filter";
    let left = [[1, 1, 0, 0, 0], [2, 2, 0, 0, 0]];
    let active = [[3, 2, 1, 60, 0], [4, 3, 1, 20, 1]];
    for (actor, role) in [(1, "left"), (2, "active"), (3, "active"), (4, "absent")] {
        let pages = json!([actor, [[left, 3], [active, 0]]]);
        assert!(validate(filter, &json!([pages, [role, 2, 76]])));
        for maker in 0..=4 {
            for target in 75..=78 {
                let eligible = (maker == 0 || maker == actor) && target <= 76 && role != "active";
                let sample = json!([[[0, maker, target, 2, 76], pages], "eligible"]);
                assert_eq!(validate("wtn-zyme#fund_eligibility", &sample), eligible);
            }
        }
    }
}
