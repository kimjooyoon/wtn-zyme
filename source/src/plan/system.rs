use crate::{Value, json};

#[rustfmt::skip]
pub(super) fn specs() -> Vec<Value> {
    let sizes = [1, 64, 4096, 65536];
    let cells = sizes.into_iter().flat_map(|n| [0, 1].map(|warm| json!([
        [160,[7,9,n,warm,1,2,3,4,202000,3030000,404000],[7,9,n,warm,1,2,3,4,200,3000,400]]
    ]))).collect::<Vec<_>>();
    let mut specs = vec![
        json!({
            "id":"wtn-zyme#capability_kernel",
            "needs":["wtn-zyme#effect_proof","wtn-zyme#reader_isolation","wtn-zyme#arm64_lower"],
            "input":["isolated_arm64_vm_el1_host_scope_el0_agents","[owner,caller,parent,child,need,epoch,token_epoch,allow]","mask_read=1_write=2_delegate=4"],
            "output":["attenuated_grant_table","access_decisions_by_epoch"],
            "probe":["delegate_then_revoke_and_reuse_slot","try_wrong_holder_stale_token_and_added_rights","limit=single_transfer_no_hardware_enforcement"],
            "reject":["rights_expansion","use_after_revoke","foreign_grant"],
            "metrics":["forged_capability"],
            "sample":[2,2,7,3,1,8,8,1]
        }),
        json!({
            "id":"wtn-zyme#arm64_scheduler",
            "needs":["wtn-zyme#arm64_lower","wtn-zyme#writer_fairness","wtn-zyme#queue_coalescing"],
            "input":["mixed_el0_cpu_io_and_backpressured_queues","[runnable,deadlocks,[[first_dispatch_us,agents],...]]"],
            "output":["per_agent_ready_to_run_trace","nearest_rank_p99_us"],
            "probe":["saturate_cores_with_256_or_more_agents","inject_exit_and_drain_blocked_queues","limit=sorted_histogram_agent_ids_and_clock_unverified"],
            "reject":["missing_dispatch","deadlock","p99_us_gt_1000"],
            "metrics":["runnable_agents","dispatch_p99","deadlocks"],
            "sample":[256,0,[[900,254],[1100,2]]]
        }),
        json!({
            "id":"wtn-zyme#page_isolation",
            "needs":["wtn-zyme#reader_isolation","wtn-zyme#arm64_lower","wtn-zyme#arena_budget"],
            "input":["per_agent_page_tables_and_guard_pages","[owner,caller,epoch,mapping_epoch,offset,len,writable,write,allow]"],
            "output":["fault_trace","protected_page_diff"],
            "probe":["remap_after_exit_and_flush_tlb","probe_cross_agent_stale_readonly_and_cross_page_access","limit=one_4096B_mapping_no_mmu_or_tlb_observation"],
            "reject":["unexpected_access_or_fault","protected_page_changed"],
            "metrics":["memory_isolation_errors"],
            "sample":[2,2,9,9,4092,4,1,1,1]
        }),
        json!({
            "id":"wtn-zyme#io_capability",
            "needs":["wtn-zyme#effect_proof","wtn-zyme#byte_conservation","wtn-zyme#reader_isolation"],
            "input":["vm_local_tool_queues_only","[granted_port,target_port,quota_B,request_B,delivered_B,external_events]"],
            "output":["queue_byte_accounting","host_boundary_trace"],
            "probe":["disable_host_devices_network_and_shared_paths","try_foreign_port_overrun_and_direct_io","limit=single_atomic_transfer_port_0_external_no_devices"],
            "reject":["any_external_event","partial_or_unauthorized_delivery"],
            "metrics":["escaped_io","forged_capability"],
            "sample":[4,4,128,64,64,0]
        }),
        json!({
            "id":"wtn-zyme#boot_image",
            "needs":["wtn-zyme#arm64_lower","wtn-zyme#translation_witness","wtn-zyme#incremental_image"],
            "input":["pinned_kernel_tools_and_boot_manifest","[build_a,build_b,boot_bytes,attempts,successes,read_only]"],
            "output":["immutable_arm64_image","clean_vm_boot_results"],
            "probe":["rebuild_twice_from_empty_roots","compare_every_loaded_image_and_restart_from_clean_ram","limit=one_image_and_aggregate_counts_only"],
            "reject":["image_byte_diff","writable_boot_media","boot_failure","boots_lt_100"],
            "metrics":["boots","image_reproducibility"],
            "sample":[[1,2],[1,2],[1,2],100,100,1]
        }),
        json!({
            "id":"wtn-zyme#recovery_image",
            "needs":["wtn-zyme#crash_replay","wtn-zyme#ledger_refinement","wtn-zyme#policy_rollback"],
            "input":["read_only_recovery_root_and_disposable_overlay","[journal,committed_count,restart,replay]"],
            "output":["restored_committed_prefix","second_restart_diff"],
            "probe":["kill_guest_before_and_after_ack","reboot_twice_and_compare_with_durable_prefix","limit=one_byte_records_no_persistence"],
            "reject":["lost_duplicate_or_uncommitted_record","non_idempotent_replay"],
            "metrics":["recovery_loss"],
            "sample":[[4,5,6],2,[4,5],[4,5]]
        }),
        json!({
            "id":"wtn-zyme#resource_ceiling",
            "needs":["wtn-zyme#arena_budget","wtn-zyme#bounded_generation","wtn-zyme#effect_proof"],
            "input":["parent_and_child_cpu_ticks_and_resident_byte_budgets","[parent_cpu,child_cpu,used_cpu,parent_B,child_B,peak_B,kernel_peak_B,deadlocks]"],
            "output":["charged_cpu_and_peak_resident_bytes","throttle_and_reclaim_trace"],
            "probe":["nest_workers_and_exhaust_each_quota","exit_under_pressure_then_check_reclaim_and_drain","limit=one_child_no_sibling_or_hardware_accounting"],
            "reject":["child_exceeds_parent","use_exceeds_limit","kernel_peak_gt_67108864","deadlock"],
            "metrics":["kernel_peak","deadlocks"],
            "sample":[12,8,8,8192,4096,4096,67108864,0]
        }),
        json!({
            "id":"wtn-zyme#self_host_compiler",
            "needs":["wtn-zyme#capability_kernel","wtn-zyme#boot_image","wtn-zyme#io_capability","wtn-zyme#resource_ceiling"],
            "input":["pinned_seed_and_compiler_source_via_tools_only","[tool_trace,first_build,second_build,bypass_calls]","tool_ids_read=1_compile=2_link=3"],
            "output":["self_compiled_arm64_compiler","fixed_point_byte_diff"],
            "probe":["use_seed_then_first_output_to_build_same_source","trace_read_compile_link_via_guest_tools_only","limit=no_compilation_or_trace_attestation"],
            "reject":["bootstrap_bytes_differ","missing_tool_step","raw_host_or_fallback_access"],
            "metrics":["bootstrap_diff","semantic_failures"],
            "sample":[[1,2,3,1,2,3],[3,4],[3,4],0]
        }),
        json!({
            "id":"wtn-zyme#reproducible_system",
            "needs":["wtn-zyme#boot_image","wtn-zyme#ecosystem_matrix","wtn-zyme#translation_witness"],
            "input":["pinned_toolchain_kernel_and_all_guest_tools","[host_a,host_b,image_a,image_b,shared_cache_hits,bypass_calls]"],
            "output":["independent_full_system_images","artifact_byte_comparison"],
            "probe":["rebuild_on_two_clean_hosts_through_tools","compare_manifest_boot_and_tool_bytes","limit=distinct_ids_do_not_prove_independence"],
            "reject":["same_builder","shared_intermediate","image_drift","tool_bypass"],
            "metrics":["independent_builders","bootstrap_diff"],
            "sample":[1,2,[3,5],[3,5],0,0]
        }),
        json!({
            "id":"wtn-zyme#trusted_upgrade",
            "needs":["wtn-zyme#candidate_frontier","wtn-zyme#capability_kernel","wtn-zyme#policy_rollback"],
            "input":["revision_bound_candidate_and_checked_proof","[active,parent,next,proof_from,proof_to,shadow,bypass,deploys,after]"],
            "output":["tool_only_shadow_verdict","unchanged_active_image"],
            "probe":["substitute_stale_parent_or_proof","boot_candidate_on_disposable_copy_without_promotion","limit=monotone_revisions_no_proof_authentication_or_deployment"],
            "reject":["revision_mismatch","downgrade","direct_access","any_deployment"],
            "metrics":["semantic_failures"],
            "sample":[3,3,4,3,4,4,0,0,3]
        }),
        json!({
            "id":"wtn-zyme#rollback_oracle",
            "needs":["wtn-zyme#recovery_image","wtn-zyme#crash_replay","wtn-zyme#policy_rollback"],
            "input":["previous_image_and_durable_state_with_receipts","[previous,state,restored,restored_state,replayed_state,bypass_calls]"],
            "output":["image_state_and_receipt_byte_diffs"],
            "probe":["interrupt_each_shadow_switch_step","restore_via_tools_and_replay_twice_on_vm_copy","limit=single_cut_byte_equality_only"],
            "reject":["wrong_boot_image","durable_state_drift","replay_drift","tool_bypass"],
            "metrics":["rollback_mismatch","semantic_failures"],
            "sample":[[7],[5,6],[7],[5,6],[5,6],0]
        }),
        json!({
            "id":"wtn-zyme#system_certification",
            "needs":["wtn-zyme#ecosystem_matrix","wtn-zyme#arm64_scheduler","wtn-zyme#page_isolation","wtn-zyme#resource_ceiling","wtn-zyme#recovery_image"],
            "input":["pinned_native_wtn_vs_whole_guest_same_host_tools_scope_work_output_and_durability",
                "[pin,sorted_functions,sorted_sizes,cells_in_function_size_cold_warm_order]",
                "pin=both_revisions_arm64_os_cpu_release_clock_and_protocol","warm=0_cold|1_warm",
                "cell=[[pair_count,native,guest],...]","pair_count=run_length_of_identical_cost_pairs",
                "lane=[pin,function,size,warm,fixture,scope,output,durable,cpu_ns,peak_rss_B,wall_ns]"],
            "output":["per_cell_cpu_rss_and_p95_wall_ratio_bounds_milli","minimum_across_all_cells","hold_or_review_only"],
            "probe":["pair_every_live_function_and_size_cold_and_warm_separately","alternate_first_side_discard_3_warmups",
                "sum_tree_cpu_ns_and_sample_concurrent_peak_rss_B_including_vm_kernel_and_tools",
                "bound_cpu_rss_medians_and_wall_p95_by_lane_extrema","joint_95pct_iid_bound_12_extrema_per_cell_0.95^14_lt_0.5",
                "lower=floor(1000*native_min/guest_max)","upper=ceil(1000*native_max/guest_min)",
                "spread_bp=ceil(10000*(upper-lower)/lower)",
                "min_pairs=max(31,14*ceil(log2(240*cells)))","limit=declared_matrix_tags_and_counts_only_no_measurement_or_independence_attestation"],
            "reject":["missing_duplicate_or_unequal_work","nonpositive_cost","pairs_lt_31_or_insufficient_confidence",
                "any_lower_milli_lt_1000000","spread_gt_300bp","any_automatic_deployment"],
            "metrics":["full_matrix","paired_samples","speedup_floor","rss_saving_floor","p95_speedup_floor","uncertainty_max","semantic_failures"],
            "sample":[7,[9],sizes,cells]
        }),
    ];
    for spec in &mut specs {
        spec["probe"].as_array_mut().unwrap().push(json!("sample=synthetic_only"));
        debug_assert!(validate(spec["id"].as_str().unwrap(), &spec["sample"]));
    }
    specs
}

fn parts<const N: usize>(v: &Value) -> Option<&[Value; N]> {
    v.as_array()?.as_slice().try_into().ok()
}

fn numbers<const N: usize>(v: &Value) -> Option<[u64; N]> {
    let mut row = [0; N];
    for (n, value) in row.iter_mut().zip(parts::<N>(v)?) {
        *n = value.as_u64()?;
    }
    Some(row)
}

fn bytes(v: &Value) -> Option<&[Value]> {
    let data = v.as_array()?;
    (!data.is_empty() && data.iter().all(|b| b.as_u64().is_some_and(|n| n <= 255))).then_some(data)
}

fn scheduler(sample: &Value) -> Option<bool> {
    let [ready, deadlocks, bins] = parts(sample)?;
    let (mut count, mut fast, mut last) = (0u64, 0, None);
    for bin in bins.as_array()? {
        let [us, n] = numbers(bin)?;
        if n == 0 || last.is_some_and(|prior| prior >= us) {
            return None;
        }
        count = count.checked_add(n)?;
        if us <= 1000 {
            fast = count;
        }
        last = Some(us);
    }
    Some(
        count == ready.as_u64()?
            && count >= 256
            && deadlocks.as_u64()? == 0
            && u128::from(fast) * 100 >= u128::from(count) * 99,
    )
}

fn axis(v: &Value) -> Option<&[Value]> {
    let items = v.as_array()?;
    let mut last = 0;
    for item in items {
        let key = item.as_u64()?;
        if key <= last {
            return None;
        }
        last = key;
    }
    (!items.is_empty()).then_some(items)
}

fn cell_bounds(cell: &Value, key: [u64; 4], confidence_min: u64) -> Option<[u64; 4]> {
    let mut task = [0; 4];
    let (mut low, mut high, mut pairs) = ([u64::MAX; 6], [0u64; 6], 0u64);
    for group in cell.as_array()? {
        let [count, native, guest] = parts(group)?;
        let n = count.as_u64()?;
        let a = numbers::<11>(native)?;
        let b = numbers::<11>(guest)?;
        if pairs == 0 {
            task.copy_from_slice(&a[4..8]);
        }
        if n == 0 || a[..4] != key || a[..8] != b[..8] || task != a[4..8] || task.contains(&0) {
            return None;
        }
        pairs = pairs.checked_add(n)?;
        for (i, &cost) in a[8..].iter().chain(&b[8..]).enumerate() {
            low[i] = low[i].min(cost);
            high[i] = high[i].max(cost);
        }
    }
    if pairs < 31 || pairs < confidence_min || low.contains(&0) {
        return None;
    }
    let bounded = (0..3).all(|i| {
        let lower = 1000 * u128::from(low[i]) / u128::from(high[i + 3]);
        let upper = (1000 * u128::from(high[i])).div_ceil(u128::from(low[i + 3]));
        lower >= 1_000_000 && (upper - lower) * 10_000 <= 300 * lower
    });
    bounded.then_some(task)
}

fn matrix(sample: &Value) -> Option<bool> {
    let [pin, functions, sizes, cells] = parts(sample)?;
    let (pin, functions, sizes, cells) = (
        pin.as_u64()?,
        axis(functions)?,
        axis(sizes)?,
        cells.as_array()?,
    );
    if pin == 0 || functions.len().checked_mul(sizes.len())?.checked_mul(2)? != cells.len() {
        return None;
    }
    let tails = 12 * cells.len() as u128;
    let confidence_min = 14 * u64::from((20 * tails).next_power_of_two().ilog2());
    for (i, [cold, warm]) in cells.as_chunks::<2>().0.iter().enumerate() {
        let function = functions[i / sizes.len()].as_u64()?;
        let size = sizes[i % sizes.len()].as_u64()?;
        let key = |mode| [pin, function, size, mode];
        if cell_bounds(cold, key(0), confidence_min)? != cell_bounds(warm, key(1), confidence_min)?
        {
            return None;
        }
    }
    Some(true)
}

fn check(id: &str, sample: &Value) -> Option<bool> {
    Some(match id.strip_prefix("wtn-zyme#")? {
        "capability_kernel" => {
            let [owner, caller, parent, child, need, epoch, token, allow] = numbers(sample)?;
            let granted = owner == caller && epoch == token && need & !child == 0;
            ![owner, caller, child, need, epoch, token].contains(&0)
                && (4..=7).contains(&parent)
                && child & !parent == 0
                && need <= 7
                && allow == u64::from(granted)
        }
        "arm64_scheduler" => return scheduler(sample),
        "page_isolation" => {
            let [owner, caller, epoch, token, at, len, rw, write, allow] = numbers(sample)?;
            let inside = at.checked_add(len).is_some_and(|end| end <= 4096);
            let granted = owner == caller && epoch == token && inside && write <= rw;
            ![owner, caller, epoch, token, len].contains(&0)
                && rw <= 1
                && write <= 1
                && allow == u64::from(granted)
        }
        "io_capability" => {
            let [port, target, quota, request, delivered, external] = numbers(sample)?;
            let permitted = port == target && request <= quota;
            ![port, quota, request].contains(&0)
                && external == 0
                && delivered == if permitted { request } else { 0 }
        }
        "boot_image" => {
            let [a, b, loaded, attempts, boots, ro] = parts(sample)?;
            bytes(a)? == bytes(b)?
                && a == loaded
                && attempts == boots
                && boots.as_u64()? >= 100
                && ro.as_u64()? == 1
        }
        "recovery_image" => {
            let [journal, count, restart, replay] = parts(sample)?;
            let prefix = bytes(journal)?.get(..usize::try_from(count.as_u64()?).ok()?)?;
            prefix == restart.as_array()? && restart == replay
        }
        "resource_ceiling" => {
            let [cpu, quota, used, ram, budget, peak, kernel, locks] = numbers(sample)?;
            used > 0
                && used <= quota
                && quota <= cpu
                && peak > 0
                && peak <= budget
                && budget <= ram
                && (1..=67_108_864).contains(&kernel)
                && locks == 0
        }
        "self_host_compiler" => {
            let [trace, first, second, bypass] = parts(sample)?;
            numbers(trace)? == [1, 2, 3, 1, 2, 3]
                && bytes(first)? == bytes(second)?
                && bypass.as_u64()? == 0
        }
        "reproducible_system" => {
            let [a, b, first, second, shared, bypass] = parts(sample)?;
            a.as_u64()? > 0
                && b.as_u64()? > 0
                && a != b
                && bytes(first)? == bytes(second)?
                && shared.as_u64()? == 0
                && bypass.as_u64()? == 0
        }
        "trusted_upgrade" => {
            let [active, base, next, from, to, vm, raw, deploys, after] = numbers(sample)?;
            active > 0
                && active == base
                && base == from
                && next > active
                && next == to
                && to == vm
                && raw == 0
                && after == active
                && deploys == 0
        }
        "rollback_oracle" => {
            let [prev, state, image, restored, replay, bypass] = parts(sample)?;
            bytes(prev)? == bytes(image)?
                && bytes(state)? == bytes(restored)?
                && restored == replay
                && bypass.as_u64()? == 0
        }
        "system_certification" => return matrix(sample),
        _ => false,
    })
}

pub(super) fn validate(id: &str, sample: &Value) -> bool {
    check(id, sample).unwrap_or(false)
}

#[test]
fn synthetic_controls() {
    #[rustfmt::skip]
    let faults = [
        ("/6",7), ("/2/0/0",1001), ("/4",4093), ("/5",1), ("/5",0), ("/1",3),
        ("/6",67108865), ("/3",1), ("/1",1), ("/7",1), ("/3/0",9), ("/3/7/0/2/6",8),
    ];
    let cases = specs();
    assert_eq!(cases.len(), faults.len());
    for (case, (path, wrong)) in cases.into_iter().zip(faults) {
        let id = case["id"].as_str().unwrap();
        let mut sample = case["sample"].clone();
        assert!(validate(id, &sample), "{id}");
        assert!(!validate(id, &Value::Null));
        *sample.pointer_mut(path).unwrap() = json!(wrong);
        assert!(!validate(id, &sample), "{id}");
    }
    assert!(validate(
        "wtn-zyme#capability_kernel",
        &json!([2, 2, 7, 3, 1, 8, 7, 0])
    ));
}

#[test]
fn every_cell_and_cost_must_clear_the_floor() {
    let id = "wtn-zyme#system_certification";
    let sample = specs().pop().unwrap()["sample"].take();
    for index in 8..=10 {
        let mut trial = sample.clone();
        let cutoff = trial[3][7][0][2][index].as_u64().unwrap() * 1000;
        trial[3][7][0][1][index] = json!(cutoff);
        assert!(validate(id, &trial));
        trial[3][7][0][1][index] = json!(cutoff - 1);
        assert!(!validate(id, &trial));
    }
    let mut trial = sample;
    trial[3][0][0][0] = json!(31);
    assert!(!validate(id, &trial));
    let mut high = trial[3][0][0].clone();
    high[0] = json!(130);
    high[1][8] = json!(210000);
    trial[3][0].as_array_mut().unwrap().push(high);
    assert!(!validate(id, &trial));
    trial[3][0][1][1][8] = json!(202000);
    assert!(validate(id, &trial));
    trial[3][0][1][0] = json!(u64::MAX);
    assert!(!validate(id, &trial));
}
