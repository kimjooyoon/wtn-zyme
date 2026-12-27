use std::collections::BTreeMap;
use std::sync::OnceLock;

pub struct Intent {
    pub goal: &'static str,
    pub decision: &'static str,
    pub gain: &'static str,
    pub reference: [&'static str; 2],
}

pub fn intents() -> &'static BTreeMap<&'static str, Intent> {
    static TABLE: OnceLock<BTreeMap<&str, Intent>> = OnceLock::new();
    TABLE.get_or_init(|| {
        #[rustfmt::skip]
        let plan = [
            ("wtn-zyme#feature_index", "discover", "pick_legal_call", "omit_full_registry", "wtn-zyme#find", "formal#find"),
            ("wtn-zyme#feature_delta", "change", "locate_affected_consumers", "skip_unchanged_inputs", "wtn-zyme#impact", "formal#affected"),
            ("wtn-zyme#gate_review", "verify", "select_sufficient_checks", "avoid_duplicate_checks", "formal#checks", "wtn-zyme#ci_delta"),
            ("wtn-zyme#delivery_octets", "inspect", "compare_approved_bytes", "avoid_lossy_reconstruction", "wtn#read", "wtn#reads"),
            ("wtn-zyme#delivery_index", "inspect", "request_missing_delivery_ranges", "skip_read_pages", "wtn#claims", "wtn#reads"),
            ("wtn-zyme#grant_snapshot", "inspect", "determine_effective_permissions", "refuse_revoked_reads", "wtn#read", "deals#input_evidence"),
            ("wtn-zyme#coverage_quote", "predict", "estimate_review_cost", "avoid_repeated_evidence", "wtn#simulate", "wtn#reviewed_intake_cost"),
            ("wtn-zyme#evidence_recheck", "verify", "reuse_authorized_evidence", "recheck_only_changed_inputs", "wtn#replay_checks", "wtn#read"),
            ("wtn-zyme#fund_eligibility", "select", "identify_qualified_work", "avoid_invalid_submissions", "wtn#fund", "wtn#reserve_fund"),
            ("wtn-zyme#payer_filter", "select", "exclude_active_payers", "skip_candidate_fetches", "wtn#fund", "wtn#find"),
            ("wtn-zyme#settlement_quote", "predict", "compute_net_receipt", "avoid_mispriced_commit", "wtn#simulate", "wtn#approved_route"),
            ("wtn-zyme#recovery_step", "resume", "find_permitted_next_read", "avoid_duplicate_payment", "wtn#reconcile", "wtn#purchase_receipts"),
            ("wtn-zyme#consumption_check", "verify", "distinguish_payment_from_use", "avoid_false_consumption", "wtn#usage", "wtn#purchase_receipts"),
            ("wtn-zyme#revision_cas", "contend", "decide_write_ownership", "prevent_double_commit", "wtn#commit_group", "lines#append"),
            ("wtn-zyme#reader_isolation", "inspect", "keep_single_revision", "avoid_torn_decision", "lines#snapshot", "wtn#reads"),
            ("wtn-zyme#queue_coalescing", "schedule", "share_identical_checks", "avoid_repeated_jobs", "wtn#bounded_queue", "wtn-zyme#queue"),
            ("wtn-zyme#crash_replay", "resume", "recover_ack_boundary", "avoid_resubmission", "lines#snapshot", "wtn#reconcile"),
            ("wtn-zyme#writer_fairness", "schedule", "bound_ready_writer_wait", "prevent_starved_work", "wtn#bounded_queue", "wtn-zyme#queue"),
            ("wtn-zyme#ledger_refinement", "verify", "compare_transition_to_model", "reject_semantic_drift", "deals#committed", "deals#replay_ledger_round"),
            ("wtn-zyme#effect_proof", "verify", "prove_effects_within_scope", "reject_authority_expansion", "wtn-zyme#program_scope", "wtn-zyme#prove"),
            ("wtn-zyme#byte_conservation", "verify", "prove_lossless_io", "avoid_corrupt_replay", "lines#read", "deals#read_bytes"),
            ("wtn-zyme#translation_witness", "compile", "relate_ir_to_execution", "reject_unsound_optimization", "wtn-zyme#compile", "wtn-zyme#prove"),
            ("wtn-zyme#proof_cache", "reuse", "identify_valid_certificates", "skip_repeated_verification", "wtn-zyme#prove", "formal#verify"),
            ("wtn-zyme#arm64_lower", "compile", "lower_typed_operations", "reduce_scalar_dispatch", "wtn-zyme#compile", "wtn-zyme#run"),
            ("wtn-zyme#incremental_image", "compile", "rebuild_edited_slice", "skip_full_relink", "wtn-zyme#compile", "wtn-zyme#link"),
            ("wtn-zyme#packed_columns", "optimize", "load_required_columns", "reduce_loaded_bytes", "wtn-zyme#packed_io", "wtn-zyme#claim_profile"),
            ("wtn-zyme#arena_budget", "optimize", "reserve_live_working_set", "reduce_peak_bytes", "wtn-zyme#compile", "wtn-zyme#link"),
            ("wtn-zyme#vector_scan", "optimize", "batch_predicate_evaluation", "reduce_scan_work", "wtn-zyme#claim_profile", "wtn-zyme#run"),
            ("wtn-zyme#compiler_counter", "predict", "attribute_compiler_cost", "detect_hidden_regressions", "wtn-zyme#measurements", "wtn-zyme#compile"),
            ("wtn-zyme#market_port", "compose", "lower_order_intents", "replace_market_roundtrips", "wtn#market", "wtn#quote"),
            ("wtn-zyme#needs_port", "compose", "derive_missing_subgoals", "avoid_replanning_known_goals", "needs#plan", "needs#gaps"),
            ("wtn-zyme#proof_port", "verify", "decide_local_policy_satisfaction", "reject_wrong_environment", "wtn#replay_checks", "wtn#version_lineage"),
            ("wtn-zyme#chain_port", "compose", "select_consistent_chain_view", "avoid_cross_fork_decisions", "wtn#two_heads", "wtn#chain"),
            ("wtn-zyme#vpn_port", "compose", "preflight_service_access", "reject_unbound_access", "wtn-vpn#route", "wtn-vpn#access"),
            ("wtn-zyme#mdm_port", "compose", "reconcile_scoped_device_queue", "avoid_duplicate_dispatch", "wtn-mdm#queue", "wtn-mdm#verify"),
            ("wtn-zyme#ecosystem_matrix", "verify", "isolate_first_native_difference", "skip_unaffected_peers", "formal#checks", "wtn-zyme#compare"),
            ("wtn-zyme#bounded_generation", "generate", "synthesize_typed_recipe", "skip_manual_program_tokens", "wtn-zyme#emit_program", "wtn-zyme#compile"),
            ("wtn-zyme#proof_reuse", "reuse", "transfer_verified_subgraphs", "avoid_reproving_lemmas", "wtn-zyme#prove", "wtn-zyme#link"),
            ("wtn-zyme#candidate_frontier", "optimize", "choose_supported_variant", "avoid_dominated_experiments", "wtn-zyme#tune", "wtn-zyme#measurements"),
            ("wtn-zyme#feedback_resume", "resume", "continue_from_evidence", "skip_completed_actions", "wtn-zyme#restore", "wtn-zyme#feedback"),
            ("wtn-zyme#semantic_dedup", "reuse", "recognize_equivalent_work", "avoid_duplicate_tasks", "wtn-zyme#task_graph", "wtn-zyme#claim_scope"),
            ("wtn-zyme#policy_rollback", "resume", "choose_safe_prior_policy", "prevent_failed_reactivation", "wtn-zyme#activate", "wtn-zyme#restore"),
            ("wtn-zyme#capability_kernel", "isolate", "derive_least_privilege", "prevent_forged_authority", "wtn-zyme#grant", "wtn-zyme#program_scope"),
            ("wtn-zyme#arm64_scheduler", "schedule", "dispatch_bounded_agent_jobs", "avoid_unfair_cpu_capture", "wtn-zyme#queue", "wtn#bounded_queue"),
            ("wtn-zyme#page_isolation", "isolate", "partition_agent_memory", "prevent_cross_task_reads", "wtn-zyme#program_scope", "wtn-zyme#image"),
            ("wtn-zyme#io_capability", "isolate", "select_permitted_io", "prevent_implicit_external_effects", "wtn-zyme#grant", "wtn-zyme#packed_io"),
            ("wtn-zyme#boot_image", "boot", "start_approved_graph", "avoid_unverified_boot_state", "wtn-zyme#image", "wtn-zyme#restore"),
            ("wtn-zyme#recovery_image", "resume", "restart_from_consistent_snapshot", "prevent_replayed_effects", "wtn-zyme#snapshot", "wtn-zyme#restore"),
            ("wtn-zyme#resource_ceiling", "isolate", "fit_task_to_host_limits", "prevent_budget_overrun", "wtn-zyme#cost", "wtn-zyme#program_scope"),
            ("wtn-zyme#self_host_compiler", "compile", "regenerate_compiler_from_ir", "remove_manual_bootstrap_steps", "wtn-zyme#compile", "wtn-zyme#link"),
            ("wtn-zyme#reproducible_system", "verify", "compare_clean_system_images", "detect_untracked_build_inputs", "wtn-zyme#image", "formal#verify"),
            ("wtn-zyme#trusted_upgrade", "change", "stage_evidence_bound_update", "reject_unapproved_update", "wtn-zyme#activate", "wtn-zyme#check"),
            ("wtn-zyme#rollback_oracle", "resume", "detect_restored_state_mismatch", "avoid_unsafe_restart", "wtn-zyme#restore", "wtn-zyme#compare"),
            ("wtn-zyme#system_certification", "verify", "decide_target_readiness", "reject_unmeasured_speedup", "wtn-zyme#measurements", "wtn-zyme#compare"),
        ];
        plan.into_iter().map(|(k,goal,decision,gain,a,b)| (k,Intent{goal,decision,gain,reference:[a,b]})).collect()
    })
}
