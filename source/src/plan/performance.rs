use crate::{Value, json};

fn timed(phase: u64, cache: u64) -> Value {
    let work = [1, 9, 7, 2, 5, cache, 1, 64, 256, 3, 8];
    let pairs: Vec<_> = (0..31)
        .map(|i| [i, i % 2, 1_200_000 + 43 * i, 500_000 + 29 * i])
        .collect();
    json!([[phase, 3, 1], work, work, pairs])
}

pub(super) fn specs() -> Vec<Value> {
    let mut specs = vec![
        json!({"id":"wtn-zyme#revision_cas","needs":["lines#append","wtn#commit_group"],
            "input":["[race,reply_ids,append_ids]","race=[base,tip,writers,conflicts]","ids=1..writers"],
            "output":["single_commit_owner","serial_revision"],
            "probe":["barrier_same_key_same_revision","replay_1024_distinct_seeds","limit=single_race_aggregate_counts"],
            "reject":["non_unit_revision_step","conflict_gap","winner_missing_or_logged_twice"],
            "metrics":["writers","schedules","concurrent_winners","double_commit"],
            "sample":[[7,8,64,63],[17],[17]]}),
        json!({"id":"wtn-zyme#reader_isolation","needs":["lines#snapshot","wtn#commit_group"],
            "input":["[before,after,pinned,racing,after_ack]","snapshot=[revision,left,right]"],
            "output":["snapshot_tuple_by_read_epoch"],
            "probe":["hold_old_pin_while_updating_both_keys","race_256_readers","limit=three_read_roles"],
            "reject":["pin_drift","mixed_revision_tuple","stale_after_ack"],
            "metrics":["parallel_readers","torn_snapshot"],
            "sample":[[7,3,1],[8,4,2],[7,3,1],[8,4,2],[8,4,2]]}),
        json!({"id":"wtn-zyme#queue_coalescing","needs":["wtn#bounded_queue","wtn-zyme#grant_snapshot"],
            "input":["[scope,revision,key,payload,job,deliveries][]","nonzero_scope_and_job"],
            "output":["logical_requests_per_job","responses_per_waiter"],
            "probe":["enqueue_duplicate_and_scope_twin","drain_to_idle","limit=3..64_accepted_requests"],
            "reject":["split_identical_work","merged_distinct_identity","missing_or_repeated_delivery"],
            "metrics":["cross_scope_merge","lost_accepted"],
            "sample":[[1,7,3,4,2,1],[1,7,3,4,2,1],[2,7,3,4,5,1]]}),
        json!({"id":"wtn-zyme#crash_replay","needs":["wtn-zyme#recovery_step","lines#append","lines#snapshot","wtn#commit_group"],
            "input":["[[initial,serial],before_flush,after_flush,after_reply]",
                "cut=[flushed,replied,commits,first_reopen,second_reopen,retries]"],
            "output":["recovered_bytes_per_cut","commit_multiplicity"],
            "probe":["discard_unflushed_tail","reopen_twice_vs_serial","limit=one_write_state_tokens"],
            "reject":["retry_after_uncertain_reply","lost_durable_write","second_reopen_diff"],
            "metrics":["lost_accepted","double_commit","restart_changes"],
            "sample":[[5,9],[0,0,0,5,5,0],[1,0,1,9,9,0],[1,1,1,9,9,0]]}),
        json!({"id":"wtn-zyme#writer_fairness","needs":["wtn#bounded_queue","wtn#commit_group"],
            "input":["[[writers,window],dispatch_ids]","reader=0","disjoint_writers=1..writers"],
            "output":["max_gap_in_dispatches_by_writer"],
            "probe":["keep_writers_ready_under_read_flood","limit=trace_up_to_64_writers_4096_dispatches"],
            "reject":["any_window_missing_writer","idle_reader_control","unknown_worker"],
            "metrics":["writers","parallel_readers","schedules","starvation"],
            "sample":[[3,4],[1,0,2,3,1,0,2,3]]}),
        json!({"id":"wtn-zyme#arm64_lower","needs":["wtn-zyme#translation_witness","wtn-zyme#compile","wtn-zyme#link"],
            "input":["[[os,ir_ops,lowered,scalar_result,native_result],gold_bytes,text_bytes]",
                "os=1_apple|2_linux"],
            "output":["aarch64_text_by_target","unsupported_ops","result_token"],
            "probe":["compare_per_target_golden_and_scalar_oracle","limit=aligned_4..4096_bytes_no_execution"],
            "reject":["fallback_op","unaligned_text","golden_diff","result_diff"],
            "metrics":["unsupported_lowering","codegen_diff"],
            "sample":[[1,1,1,8,8],[31,32,3,213],[31,32,3,213]]}),
        json!({"id":"wtn-zyme#incremental_image","needs":["wtn-zyme#compile","wtn-zyme#link","wtn-zyme#translation_witness"],
            "input":["phase=2","warm_full_rebuild_vs_warm_patch","same_parent_edit_and_target"],
            "output":["full_and_patched_image_bytes","delta_p95_us"],
            "probe":["mutate_leaf_then_import","include_relink_and_invalidation","compare_final_image"],
            "reject":["stale_dependents","different_image","delta_p95_ns>1000000"],
            "metrics":["compile_pairs","delta_p95","codegen_diff","compiler_error"],
            "sample":timed(2,2)}),
        json!({"id":"wtn-zyme#packed_columns","needs":["wtn-zyme#claim_profile","wtn-zyme#compile"],
            "input":["[rows,packed_bytes]","row=[key_u16,value_u32]"],
            "output":["little_endian_keys_then_values","packed_size_bytes","peak_rss_bytes"],
            "probe":["repack_ordered_rows_with_duplicate_keys","measure_pack_peak","limit=repack_1..65536_rows_no_rss"],
            "reject":["truncation","permuted_lanes","padding_or_trailing_bytes"],
            "metrics":["compiler_peak","unbounded_allocations"],
            "sample":[[[1,258],[260,3]],[1,0,4,1,2,1,0,0,3,0,0,0]]}),
        json!({"id":"wtn-zyme#arena_budget","needs":["wtn-zyme#compile","wtn-zyme#link"],
            "input":["[[cap,high_water,peak_rss,spills],allocations]","allocation=[size,align,end]"],
            "output":["charged_bytes_including_padding","compiler_peak_bytes"],
            "probe":["replay_bump_offsets","touch_pages_in_isolated_process","limit=one_arena_1..4096_allocations"],
            "reject":["non_power_of_two_alignment","overflow_or_spill","peak_rss>67108864","end_mismatch"],
            "metrics":["compiler_peak","unbounded_allocations"],
            "sample":[[64,12,4096,0],[[3,1,3],[4,8,12]]]}),
        json!({"id":"wtn-zyme#vector_scan","needs":["wtn-zyme#claim_profile","wtn-zyme#link","wtn-zyme#translation_witness"],
            "input":["phase=3","native_wtn_vs_linked_neon","same_predicate_order_and_tail"],
            "output":["ordered_hits","minimum_paired_runtime_ratio_milli"],
            "probe":["include_pack_and_materialize","unaligned_heads_scalar_tails","consume_all_hits"],
            "reject":["different_hits","dropped_tail","any_reference_ns<2*candidate_ns"],
            "metrics":["runtime_ratio","compiler_error"],
            "sample":timed(3,2)}),
        json!({"id":"wtn-zyme#compiler_counter","needs":["wtn-zyme#compile","wtn-zyme#link","wtn-zyme#claim_profile"],
            "input":["phase=1","pinned_cold_full_vs_candidate_cold_full","same_input_ir_nodes"],
            "output":["compile_p95_us","nodes_per_second_at_p95","relative_spread_bp"],
            "probe":["reset_cache_each_trial","time_parse_through_link","cycles_only_when_counted"],
            "reject":["compile_p95_ns>5000000","nodes_per_second_at_p95<100000"],
            "metrics":["compile_pairs","compile_p95","compile_rate","compiler_error"],
            "sample":timed(1,1)}),
    ];
    for spec in &mut specs {
        spec["probe"]
            .as_array_mut()
            .unwrap()
            .push(json!("sample=synthetic_only"));
        if spec["metrics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m == "compile_pairs" || m == "runtime_ratio")
        {
            spec["input"].as_array_mut().unwrap().extend([
                json!("[[phase,warmups,tick_ns],reference,candidate,pairs]"),
                json!("nonzero_side=[arm64_os,cpu,revision,fixture,scope,cache,durability,events,nodes,result,state]"),
                json!("os=1_apple|2_linux cache=1_cold|2_warm events=1|64|4096|65536"),
                json!("pair=[index,first_side=index%2,reference_ns,candidate_ns]"),
                json!("index=0..n-1 first_side=0_reference|1_candidate"),
            ]);
            spec["probe"].as_array_mut().unwrap().extend([
                json!("release_monotonic_ns_3_warmups_then_31..4096_pairs_per_cell"),
                json!("isolate_arm64_os_cpu_cache_fixture_size_and_phase"),
                json!("nearest_rank_p50_p95_each_side_spread_bp=10000*(max-min)/p50"),
                json!("limit=one_cell_shared_tokens_no_hardware_attestation"),
            ]);
            spec["reject"].as_array_mut().unwrap().extend([
                json!("side_mismatch_or_pooled_cells"),
                json!("elapsed_below_100_ticks_or_spread_bp>300"),
            ]);
        }
    }
    debug_assert!(
        specs
            .iter()
            .all(|s| validate(s["id"].as_str().unwrap(), &s["sample"]))
    );
    specs
}

fn fields<const N: usize>(v: &Value) -> Option<&[Value; N]> {
    v.as_array()?.as_slice().try_into().ok()
}

fn row<const N: usize>(v: &Value) -> Option<[u64; N]> {
    let mut values = [0; N];
    for (n, item) in values.iter_mut().zip(fields::<N>(v)?) {
        *n = item.as_u64()?;
    }
    Some(values)
}

fn bounded(v: &Value, max: usize) -> Option<&[Value]> {
    let a = v.as_array()?;
    (1..=max).contains(&a.len()).then_some(a)
}

fn coalescing(v: &Value) -> Option<bool> {
    let (mut duplicate, mut twin) = (false, false);
    let mut prior: Vec<[u64; 6]> = Vec::new();
    for request in bounded(v, 64)? {
        let r = row(request)?;
        if r[0] == 0 || r[4] == 0 || r[5] != 1 {
            return Some(false);
        }
        for p in &prior {
            let same = p[..4] == r[..4];
            if same != (p[4] == r[4]) {
                return Some(false);
            }
            duplicate |= same;
            twin |= !same && p[1..4] == r[1..4];
        }
        prior.push(r);
    }
    Some(duplicate && twin)
}

fn fairness(v: &Value) -> Option<bool> {
    let [head, trace] = fields(v)?;
    let [writers, window] = row(head)?;
    let slots = bounded(trace, 4096)?;
    if !(1..=64).contains(&writers) || !(writers..=slots.len() as u64).contains(&window) {
        return None;
    }
    let mut last = [0; 65];
    for (i, slot) in slots.iter().enumerate() {
        let id = slot.as_u64()?;
        if id > writers || (id > 0 && (i + 1) - last[id as usize] > window as usize) {
            return Some(false);
        }
        last[id as usize] = i + 1;
    }
    Some(
        last[0] > 0
            && last[1..=writers as usize]
                .iter()
                .all(|t| slots.len() - t < window as usize),
    )
}

fn packed(v: &Value) -> Option<bool> {
    let [records, image] = fields(v)?;
    let records = bounded(records, 65536)?;
    let mut keys = Vec::with_capacity(2 * records.len());
    let mut values = Vec::with_capacity(4 * records.len());
    for record in records {
        let [key, value] = row(record)?;
        keys.extend(u16::try_from(key).ok()?.to_le_bytes());
        values.extend(u32::try_from(value).ok()?.to_le_bytes());
    }
    Some(
        keys.into_iter()
            .chain(values)
            .map(|b| Some(u64::from(b)))
            .eq(image.as_array()?.iter().map(Value::as_u64)),
    )
}

fn arena(v: &Value) -> Option<bool> {
    let [head, allocations] = fields(v)?;
    let [cap, high, rss, spills] = row(head)?;
    let mut used = 0_u64;
    for allocation in bounded(allocations, 4096)? {
        let [size, align, end] = row(allocation)?;
        if size == 0 || !align.is_power_of_two() {
            return None;
        }
        used = used.checked_next_multiple_of(align)?.checked_add(size)?;
        if end != used || used > cap {
            return Some(false);
        }
    }
    Some(spills == 0 && high == used && high <= rss && rss <= 67_108_864)
}

fn p95(times: &mut [u64]) -> Option<u64> {
    times.sort_unstable();
    let n = times.len();
    let spread = u128::from(times[n - 1] - times[0]) * 10000;
    (spread <= u128::from(times[(n - 1) / 2]) * 300).then_some(times[(95 * n).div_ceil(100) - 1])
}

fn paired(v: &Value, phase: u64) -> Option<bool> {
    let [head, reference, candidate, pairs] = fields(v)?;
    let [kind, warmups, tick] = row(head)?;
    let work = row::<11>(reference)?;
    let pairs = bounded(pairs, 4096)?;
    if kind != phase
        || warmups != 3
        || tick == 0
        || pairs.len() < 31
        || work.contains(&0)
        || work != row(candidate)?
        || work[0] > 2
        || work[5] > 2
        || (phase < 3 && work[5] != phase)
        || !matches!(work[7], 1 | 64 | 4096 | 65536)
    {
        return None;
    }
    let mut a = Vec::with_capacity(pairs.len());
    let mut b = Vec::with_capacity(pairs.len());
    for (i, pair) in pairs.iter().enumerate() {
        let [index, first, base, test] = row(pair)?;
        if index != i as u64
            || first != index % 2
            || base.min(test) < tick.checked_mul(100)?
            || (phase == 3 && base / 2 < test)
        {
            return Some(false);
        }
        a.push(base);
        b.push(test);
    }
    p95(&mut a)?;
    let tail = p95(&mut b)?;
    Some(match phase {
        1 => tail <= 5_000_000 && u128::from(work[8]) * 10_000 >= u128::from(tail),
        2 => tail <= 1_000_000,
        _ => true,
    })
}

fn check(id: &str, v: &Value) -> Option<bool> {
    Some(match id.strip_prefix("wtn-zyme#")? {
        "revision_cas" => {
            let [race, replies, commits] = fields(v)?;
            let [base, tip, writers, conflicts] = row(race)?;
            let [winner] = row(replies)?;
            writers >= 64
                && conflicts == writers - 1
                && base.checked_add(1)? == tip
                && (1..=writers).contains(&winner)
                && row(commits)? == [winner]
        }
        "reader_isolation" => {
            let [before, after, pin, race, latest] = fields(v)?;
            let a = row::<3>(before)?;
            let b = row::<3>(after)?;
            let seen = row(race)?;
            a[0].checked_add(1)? == b[0]
                && a[1] != b[1]
                && a[2] != b[2]
                && row(pin)? == a
                && (seen == a || seen == b)
                && row(latest)? == b
        }
        "queue_coalescing" => coalescing(v)?,
        "crash_replay" => {
            let [states, before, flushed, replied] = fields(v)?;
            let [old, new] = row(states)?;
            old != new
                && row(before)? == [0, 0, 0, old, old, 0]
                && row(flushed)? == [1, 0, 1, new, new, 0]
                && row(replied)? == [1, 1, 1, new, new, 0]
        }
        "writer_fairness" => fairness(v)?,
        "arm64_lower" => {
            let [head, golden, emitted] = fields(v)?;
            let [os, ops, lowered, scalar, native] = row(head)?;
            let bytes = bounded(golden, 4096)?;
            matches!(os, 1 | 2)
                && ops > 0
                && ops == lowered
                && scalar == native
                && bytes.len().is_multiple_of(4)
                && bytes.iter().all(|b| b.as_u64().is_some_and(|n| n <= 255))
                && golden == emitted
        }
        "incremental_image" => paired(v, 2)?,
        "packed_columns" => packed(v)?,
        "arena_budget" => arena(v)?,
        "vector_scan" => paired(v, 3)?,
        "compiler_counter" => paired(v, 1)?,
        _ => return None,
    })
}

pub(super) fn validate(id: &str, sample: &Value) -> bool {
    check(id, sample) == Some(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthetic_controls() {
        for spec in specs() {
            let id = spec["id"].as_str().unwrap();
            let mut s = spec["sample"].clone();
            assert!(validate(id, &s), "{id}");
            assert!(!validate(id, &Value::Null));
            match id.strip_prefix("wtn-zyme#").unwrap() {
                "revision_cas" => s[2] = json!([17, 17]),
                "reader_isolation" => s[3][2] = json!(1),
                "queue_coalescing" => s[2][4] = json!(2),
                "crash_replay" => s[2][5] = json!(1),
                "writer_fairness" => s[1][3] = json!(2),
                "arm64_lower" => s[2][0] = json!(30),
                "incremental_image" => s[2][9] = json!(4),
                "packed_columns" => s[1][4] = json!(1),
                "arena_budget" => s[1][1][2] = json!(7),
                "vector_scan" => s[2][7] = json!(1),
                "compiler_counter" => s[3][0][3] = json!(700000),
                _ => panic!("{id}"),
            }
            assert!(!validate(id, &s), "{id}");
        }
    }

    #[test]
    fn paired_floor_and_noise() {
        let mut s = timed(3, 2);
        for pair in s[3].as_array_mut().unwrap() {
            pair[2] = json!(1000);
            pair[3] = json!(500);
        }
        for (ns, ok) in [(1000, true), (999, false), (1030, true), (1031, false)] {
            s[3][0][2] = json!(ns);
            assert_eq!(validate("wtn-zyme#vector_scan", &s), ok);
        }
    }

    #[test]
    fn cold_tail_and_rate() {
        let mut s = timed(1, 1);
        for pair in s[3].as_array_mut().unwrap() {
            pair[3] = json!(5_000_000);
        }
        s[3][0][3] = json!(5_000_001);
        for (nodes, ok) in [(499, false), (500, true)] {
            s[1][8] = json!(nodes);
            s[2][8] = json!(nodes);
            assert_eq!(validate("wtn-zyme#compiler_counter", &s), ok);
        }
        s[3][1][3] = json!(5_000_001);
        assert!(!validate("wtn-zyme#compiler_counter", &s));
    }
}
