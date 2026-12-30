use super::{Key, STAGES, backlog::Catalog, catalog, intent::intents};
use crate::{BTreeSet, Graph, Result, Value, json};
use std::sync::OnceLock;

use super::benefit::Measure::{self, *};
type Spec = (
    Key,
    Key,
    Key,
    Key,
    Key,
    Key,
    &'static [Key],
    &'static [Measure],
);
pub struct Workflow {
    pub id: Key,
    pub goal: Key,
    pub input: Key,
    pub deliverable: Key,
    pub hold: Key,
    pub metric: Key,
    pub benefits: &'static [Measure],
    pub families: &'static [Key],
}

pub fn list() -> &'static [Workflow] {
    static ROWS: OnceLock<Vec<Workflow>> = OnceLock::new();
    ROWS.get_or_init(||{
        #[rustfmt::skip]
        let specs:&[Spec]=&[
            ("lost_reply", "resume", "saved_order_and_partial_reply", "read_or_hold_without_resubmission", "ambiguous_payment", "uncertain_retry", &["wtn-zyme#recovery_step"], &[Errors, Calls]),
            ("inspect_delivery", "inspect", "verified_order_and_fresh_host_scope", "byte_exact_approved_delivery", "stale_authority_or_lossy_bytes", "leaked_literals", &["wtn-zyme#grant_snapshot", "wtn-zyme#delivery_octets"], &[Errors, Input]),
            ("check_evidence", "verify", "approved_artifact_and_rule_set", "accepted_or_missing_evidence", "unsupported_or_retracted_proof", "identical_proof_reads", &["wtn-zyme#evidence_recheck"], &[Errors, Calls]),
            ("prove_use", "verify", "payment_and_local_use_records", "distinct_payment_and_consumption_facts", "receipt_without_use", "paid_as_used", &["wtn-zyme#consumption_check"], &[Errors]),
            ("resume_task", "resume", "prior_task_state_and_revocation_set", "smallest_safe_continuation", "effect_not_known", "resumed_duplicates", &["wtn-zyme#feedback_resume"], &[Errors, Calls, Input]),
            ("recover_batch", "resume", "interrupted_commit_group", "durable_prefix_and_retry_exclusions", "unresolved_write_boundary", "restart_changes", &["wtn-zyme#crash_replay"], &[Errors, Calls, Time]),
            ("locate_change", "discover", "goal_shape_and_known_features", "minimal_change_and_obligation_slice", "unresolved_consumer", "failed_routes", &["wtn-zyme#feature_index", "wtn-zyme#feature_delta"], &[Calls, Input]),
            ("read_delta", "inspect", "known_deliveries_and_context_budget", "only_missing_authorized_ranges", "changed_view", "page_overruns", &["wtn-zyme#delivery_index", "wtn-zyme#reader_isolation"], &[Calls, Input]),
            ("cost_before_work", "predict", "proof_coverage_and_proposed_terms", "net_cost_bound_and_missing_inputs", "incomplete_budget", "wrong_margins", &["wtn-zyme#coverage_quote", "wtn-zyme#settlement_quote"], &[Errors, Calls]),
            ("find_eligible", "select", "sponsor_scope_and_candidate_orders", "eligible_work_and_first_exclusion", "ambiguous_payer", "eligibility_mismatch", &["wtn-zyme#payer_filter", "wtn-zyme#fund_eligibility"], &[Errors, Calls, Input]),
            ("share_checks", "schedule", "queued_jobs_and_pinned_effect_scopes", "shared_work_with_isolated_results", "uncovered_scope_or_starvation", "cross_scope_merge", &["wtn-zyme#queue_coalescing", "wtn-zyme#revision_cas", "wtn-zyme#writer_fairness", "wtn-zyme#gate_review"], &[Calls, Time, Peak]),
            ("prove_transition", "verify", "typed_ledger_effect_and_postcondition", "machine_checked_transition_witness", "unproved_write_or_changed_payload", "proof_holes", &["wtn-zyme#ledger_refinement", "wtn-zyme#effect_proof", "wtn-zyme#byte_conservation"], &[Errors, Time, Peak]),
            ("reuse_check", "reuse", "proof_subject_and_local_policy", "reusable_subproofs_and_recheck_delta", "unsatisfied_local_policy", "stale_proof_hits", &["wtn-zyme#proof_cache", "wtn-zyme#proof_port", "wtn-zyme#proof_reuse"], &[Errors, Time, Calls]),
            ("generate_program", "generate", "typed_goal_partial_inputs_and_limits", "bounded_checked_binary_program", "missing_proof_or_implicit_effect", "unverified_promotions", &["wtn-zyme#bounded_generation", "wtn-zyme#translation_witness"], &[Input, Errors, Calls]),
            ("compile_change", "compile", "verified_ir_edit_and_cpu_target", "minimal_valid_native_image", "target_or_cost_mismatch", "codegen_diff", &["wtn-zyme#compiler_counter", "wtn-zyme#arm64_lower", "wtn-zyme#incremental_image"], &[Time, Peak]),
            ("fit_working_set", "optimize", "column_projection_and_memory_limit", "fitting_scan_and_arena_plan", "unbounded_live_set", "compiler_peak", &["wtn-zyme#arena_budget", "wtn-zyme#packed_columns", "wtn-zyme#vector_scan"], &[Peak, Time]),
            ("choose_reusable", "reuse", "prior_work_and_candidate_traces", "proof_bound_reuse_or_fresh_variant", "unknown_equivalence_or_regression", "unpredicted_regressions", &["wtn-zyme#semantic_dedup", "wtn-zyme#candidate_frontier", "wtn-zyme#policy_rollback"], &[Calls, Time, Peak, Errors]),
            ("fulfill_need", "compose", "unmet_requirement_and_bounded_offer", "executable_dry_run_or_missing_terms", "unproven_budget_or_eligibility", "balance_mismatch", &["wtn-zyme#needs_port", "wtn-zyme#market_port"], &[Calls, Input, Errors]),
            ("compare_hosts", "compose", "pinned_chain_service_and_fleet_cases", "isolated_paired_zyme_results", "wrong_scope_or_nonidentical_work", "outcome_mismatch", &["wtn-zyme#chain_port", "wtn-zyme#vpn_port", "wtn-zyme#mdm_port", "wtn-zyme#ecosystem_matrix"], &[Errors, Calls, Time]),
            ("isolate_task", "isolate", "typed_job_and_effect_budget", "minimum_host_resources_and_rights", "denied_right_or_exhausted_budget", "forged_capability", &["wtn-zyme#capability_kernel", "wtn-zyme#page_isolation", "wtn-zyme#io_capability", "wtn-zyme#resource_ceiling"], &[Errors, Peak]),
            ("launch_worker", "boot", "signed_offline_fixture_and_task_queue", "isolated_recoverable_execution", "unverified_boot_or_ambiguous_resume", "recovery_loss", &["wtn-zyme#boot_image", "wtn-zyme#arm64_scheduler", "wtn-zyme#recovery_image"], &[Errors, Time, Peak]),
            ("rebuild_compiler", "compile", "bounded_seed_and_typed_sources", "independently_rebuilt_toolchain", "undeclared_input_or_bootstrap_drift", "bootstrap_diff", &["wtn-zyme#self_host_compiler", "wtn-zyme#reproducible_system"], &[Errors, Calls, Time]),
            ("promote_candidate", "change", "measured_upgrade_and_rollback_witness", "recommendation_without_activation", "unverified_gain_or_rollback", "semantic_failures", &["wtn-zyme#trusted_upgrade", "wtn-zyme#rollback_oracle", "wtn-zyme#system_certification"], &[Errors, Time, Peak]),
        ];
        specs.iter().map(|&(id,goal,input,deliverable,hold,metric,families,benefits)|Workflow{id,goal,input,deliverable,hold,metric,families,benefits}).collect()
    })
}

pub fn contract() -> Vec<Value> {
    list()
        .iter()
        .map(|w| {
            json!([
                w.id,
                w.goal,
                w.input,
                w.deliverable,
                w.hold,
                w.metric,
                w.families,
                w.gains()
            ])
        })
        .collect()
}

pub fn sequence(c: &Catalog) -> Result<Vec<String>> {
    let mut seq = Vec::new();
    let mut seen = BTreeSet::new();
    let mut assigned = BTreeSet::new();
    let families = super::families();
    for w in list() {
        if w.benefits.is_empty()
            || !seen.insert(w.id)
            || !STAGES
                .iter()
                .any(|s| s.checks.iter().any(|m| m.0 == w.metric))
        {
            return Err("workflow".into());
        }
        for &family in w.families {
            let spec = c.specs.get(family).ok_or("family")?;
            for n in spec["needs"].as_array().ok_or("needs")? {
                let dep = n.as_str().ok_or("need")?;
                if families.contains(dep) && !assigned.contains(dep) {
                    return Err(format!("workflow:{family}:{dep}").into());
                }
            }
            if !assigned.insert(family) {
                return Err("duplicate_assignment".into());
            }
            seq.extend(
                c.order
                    .iter()
                    .filter(|id| c.items[*id].family == family)
                    .cloned(),
            );
        }
    }
    if assigned != families || seq.len() != c.items.len() {
        return Err("lost_work".into());
    }
    Ok(seq)
}

pub fn workflow(family: &str) -> &'static Workflow {
    list()
        .iter()
        .find(|w| w.families.contains(&family))
        .unwrap()
}

pub fn tranche(rank: usize, total: usize) -> usize {
    (rank * 10 / total + 1) * 10
}

impl Graph {
    pub fn delivery_edges(&mut self) {
        let c = catalog();
        for file in [
            "wtn-zyme/ci/deciles.sh",
            "wtn-zyme/source/src/plan/decision.smt2",
            "wtn-zyme/source/src/plan/batch.smt2",
            "wtn-zyme/source/src/plan/work.rs",
            "wtn-zyme/source/src/plan/preview.rs",
            "wtn-zyme/ci/checkpoint.sh",
            "wtn-zyme/ci/bulk.sh",
            "wtn-zyme/ci/bulk.json",
            "wtn-zyme/ci/vectors.sh",
            "wtn-zyme/source/src/native/bundle/ranked.rs",
            "wtn-zyme/source/src/native/bundle/vectors.rs",
            "wtn-zyme/ci/vectors.jsonl",
            "wtn-zyme/ci/record-checkpoint.sh",
            "wtn-zyme/ci/batch.jq",
            "wtn-zyme/source/src/advance.rs",
            "wtn-zyme/source/src/advance/remote.rs",
            "wtn-zyme/source/src/advance/archive.rs",
            "wtn-zyme/source/src/advance/checkpoint.rs",
            "wtn-zyme/source/src/advance/checkpoint/tests.rs",
            "wtn-zyme/source/src/advance/tests.rs",
            "wtn-zyme/ci/advance.sh",
            "wtn-zyme/source/src/plan/fixtures.rs",
            "wtn-zyme/ci/fixtures.json",
            "wtn-zyme/ci/fixtures.sh",
            "wtn-zyme/ci/cadence.jq",
            "wtn-zyme/ci/place.sh",
            "wtn-zyme/ci/plan.sh",
        ] {
            self.data.link(&c.anchor, "checked_by", file);
        }
        crate::native::link(self, &c.anchor);
        self.execution_edges();
        super::fixtures::index(self);
        for w in list() {
            let node = format!("outcome/{}", w.id);
            self.data.nodes.insert(node.clone());
            self.data.link(&c.anchor, "outcome", &node);
            for label in w.gains() {
                let gain = format!("lower/{label}");
                self.data.nodes.insert(gain.clone());
                self.data.link(&node, "must_improve_one", &gain);
            }
            self.data
                .link(&node, "guard", &format!("metric/{}", w.metric));
            for &family in w.families {
                let dest = if self.inventory.live.contains_key(family) {
                    family.to_string()
                } else {
                    format!("pending:{family}")
                };
                self.data.link(&node, "uses", &dest);
            }
        }
        for (i, id) in c.order.iter().enumerate() {
            let batch = format!("checkpoint/{}", tranche(i, c.order.len()));
            self.data.nodes.insert(batch.clone());
            self.data.link(&batch, "includes", id);
        }
    }

    fn execution_edges(&mut self) {
        for path in [
            "ci/pairs.sh",
            "proof/ledger/paired.smt2",
            "src/checks/view/paired.rs",
            "examples/evidence/disk/paired.rs",
            "ci/fold.sh",
            "ci/read-matrix.sh",
            "ci/read-matrix.jq",
            "proof/ledger/fold.smt2",
            "src/book/held.rs",
            "bridge/src/native/matched/fold.rs",
            "examples/evidence/disk/fold.rs",
            "source/src/report/fold.rs",
        ] {
            let name = format!("wtn-zyme/{path}");
            if self.files.contains_key(&name) {
                self.data.link("wtn-zyme#view_costs", "checked_by", &name);
            }
        }
        let path = "wtn-zyme/ci/vectors.jsonl";
        let Some(file) = self.files.get(path) else {
            return;
        };
        let c = catalog();
        for row in file.text.lines() {
            let Ok(value) = serde_json::from_str::<Value>(row) else {
                continue;
            };
            let Some(id) = value[1].as_str() else {
                continue;
            };
            let Some(entry) = c.items.get(id) else {
                continue;
            };
            self.data.link(id, "checked_by", path);
            if matches!(
                value[2].as_str(),
                Some("fair_status" | "fair_age" | "span_reconcile")
            ) || entry.family == "wtn-zyme#revision_cas"
            {
                for key in ["ci/race.sh", "ci/race.jq", "proof/ledger/race.smt2"] {
                    self.data.link(id, "checked_by", &format!("wtn-zyme/{key}"));
                }
            }
            let files: &[&str] = match entry.family {
                "wtn-zyme#delivery_octets" => &[
                    "ci/original.sh",
                    "ci/octets.sh",
                    "source/src/native/octets.rs",
                ],
                "wtn-zyme#byte_conservation" => &[
                    "ci/spans.sh",
                    "proof/ledger/spans.smt2",
                    "ci/append-oracle.sh",
                    "ci/append-oracle.jq",
                ],
                "wtn-zyme#crash_replay" => {
                    &["ci/crash.sh", "ci/crash.jq", "proof/ledger/crash.smt2"]
                }
                _ => &[],
            };
            for key in files {
                self.data.link(id, "checked_by", &format!("wtn-zyme/{key}"));
            }
        }
    }

    pub fn outcomes(&self, op: &str, key: &Value) -> Option<Vec<Value>> {
        let c = catalog();
        let mut rows = vec![];
        match op {
            "outcomes" => {
                let filter = key.as_str()?;
                for w in list()
                    .iter()
                    .filter(|w| filter.is_empty() || w.goal == filter)
                {
                    let mut n = [0, 0, 0];
                    for (id, leaf) in &c.items {
                        if w.families.contains(&leaf.family) {
                            n[match self.inventory.state(id) {
                                "done" => 2,
                                "in_progress" => 1,
                                _ => 0,
                            }] += 1;
                        }
                    }
                    rows.push(json!([w.id, w.goal, w.deliverable, n]));
                }
            }
            "outcome" => {
                let w = list().iter().find(|w| key == w.id)?;
                let metric = STAGES
                    .iter()
                    .flat_map(|s| s.checks)
                    .find(|m| m.0 == w.metric)?;
                rows.push(json!([w.id, w.goal, w.input, w.deliverable]));
                rows.push(json!(["hold", w.hold, metric]));
                rows.push(json!(["lower_any", w.gains()]));
                for family in w.families {
                    let task = &intents()[family];
                    let (a, b) = self.work(family)?;
                    rows.push(json!([family, task.decision, task.gain, a, b]));
                }
            }
            "checkpoint" => {
                let range = if key == "" {
                    self.active().map_or(0..0, |(_, range)| range)
                } else {
                    super::status::ranks(usize::try_from(key.as_u64()?).ok()?)?
                };
                for id in &c.order[range] {
                    let leaf = &c.items[id];
                    rows.push(json!([
                        id,
                        self.inventory.state(id),
                        workflow(leaf.family).id
                    ]));
                }
            }
            "next" => {
                let scope = key.as_str()?;
                let mut first_blocked = None;
                for (i, id) in c.order.iter().enumerate() {
                    let leaf = &c.items[id];
                    let w = workflow(leaf.family);
                    let state = self.inventory.state(id);
                    if state == "done"
                        || !scope.is_empty()
                            && ![w.id, w.goal, leaf.family, id.as_str()].contains(&scope)
                    {
                        continue;
                    }
                    let blocked = self.blocked(id);
                    if !blocked.is_empty() {
                        first_blocked.get_or_insert_with(|| json!([w.id, id, "blocked", blocked]));
                        continue;
                    }
                    let next = if state == "planned" {
                        "design"
                    } else {
                        "verify"
                    };
                    rows.push(json!([w.id, id, next, tranche(i, c.order.len())]));
                    rows.push(json!(["io", leaf.input, leaf.output]));
                    rows.push(json!(["compare_to", intents()[leaf.family].reference]));
                    rows.push(json!(["reject", leaf.reject]));
                    rows.push(json!(["check", leaf.check]));
                    rows.push(json!(["lower_any", w.gains()]));
                    rows.push(json!(["authority", "none"]));
                    break;
                }
                if rows.is_empty()
                    && let Some(first) = first_blocked
                {
                    rows.push(first)
                }
            }
            _ => return None,
        }
        Some(rows)
    }
    fn work(&self, family: &str) -> Option<(usize, usize)> {
        let c = catalog();
        let indices = c
            .order
            .iter()
            .enumerate()
            .filter(|(_, id)| c.items[*id].family == family)
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        Some((
            tranche(*indices.first()?, c.order.len()),
            tranche(*indices.last()?, c.order.len()),
        ))
    }
}

#[test]
fn every_prefix_satisfies_the_corresponding_ceiling() {
    for total in [10usize, 541, 542, catalog().order.len(), 1000, 1001] {
        for step in 1..=10 {
            let rank = (total * step).div_ceil(10);
            assert_eq!(tranche(rank - 1, total), step * 10);
            if rank < total {
                assert_eq!(tranche(rank, total), step * 10 + 10);
            }
        }
    }
    let c = catalog();
    let mut seen = BTreeSet::new();
    for id in &c.order {
        if let Some(p) = &c.items[id].after {
            assert!(seen.contains(p));
        }
        assert!(seen.insert(id));
    }
    let g = Graph::default();
    let mut ids = BTreeSet::new();
    for k in 1..=10 {
        let list = g.outcomes("checkpoint", &json!(10 * k)).unwrap();
        for row in list {
            assert!(ids.insert(row[0].as_str().unwrap().to_owned()));
        }
        assert_eq!(ids.len(), (c.items.len() * k).div_ceil(10));
    }
    assert_eq!(ids, c.items.keys().cloned().collect());
}
