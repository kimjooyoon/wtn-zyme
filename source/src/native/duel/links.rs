use super::*;
pub(crate) fn link_ledger(g: &mut crate::Graph, node: &str) {
    for (id, file) in [
        (REVIEW_ID, REVIEW_FILE),
        ("wtn-zyme#original_build", original::FILE),
        ("wtn-zyme#push_range", crate::change::FILE),
        ("wtn-zyme#checked_plan", columns::optimize::FILE),
        ("wtn-zyme#preview_group_plan", columns::group::FILE),
        ("wtn-zyme#preview_window", columns::group::window::FILE),
        ("wtn-zyme#preview_group", columns::group::FILE),
        ("wtn-zyme#preview_group_costs", columns::group::FILE),
        ("wtn-zyme#resident_choice", columns::optimize::FILE),
        (GATHER_ID, GATHER_FILE),
        ("wtn-zyme#scatter_reads", SCATTER_FILE),
        ("wtn-zyme#wtn_snapshot_scatter", SCATTER_FILE),
        ("wtn-zyme#scatter_costs", SHORT_FILE),
        ("wtn-zyme#review_table", TABLE_FILE),
        ("wtn-zyme#review_table_costs", TABLE_FILE),
        ("wtn-zyme#commit_events", phase::events::FILE),
        ("wtn-zyme#wtn_commit_events", phase::events::FILE),
        ("wtn-zyme#event_commit_costs", phase::events::FILE),
        ("wtn-zyme#event_pick", history::PICK_FILE),
        ("wtn-zyme#event_pick_prefix", history::PICK_FILE),
        ("wtn-zyme#wtn_event_pick", history::PICK_FILE),
        ("wtn-zyme#event_pick_costs", history::PICK_FILE),
        ("wtn-zyme#event_history", history::FILE),
        ("wtn-zyme#wtn_event_history", history::FILE),
        ("wtn-zyme#event_history_costs", history::FILE),
        ("wtn-zyme#event_recovery", recovery::FILE),
        ("wtn-zyme#wtn_event_recovery", recovery::FILE),
        ("wtn-zyme#event_recovery_costs", recovery::FILE),
        ("wtn-zyme#commit_phases", phase::commit::FILE),
        ("wtn-zyme#wtn_commit_phases", phase::commit::FILE),
        ("wtn-zyme#phase_commit_costs", phase::commit::FILE),
        ("wtn-zyme#phase_scan", phase::FILE),
        ("wtn-zyme#wtn_phase_snapshot", phase::FILE),
        ("wtn-zyme#phase_costs", phase::FILE),
        ("wtn-zyme#phase_layout", phase::layout::FILE),
        ("wtn-zyme#phase_layout_costs", phase::layout::FILE),
        ("wtn-zyme#phase_pack", phase::pack::FILE),
        ("wtn-zyme#phase_pack_costs", phase::pack::FILE),
        ("wtn-zyme#phase_wire", phase::wire::FILE),
        ("wtn-zyme#phase_reuse", phase::wire::FILE),
        ("wtn-zyme#phase_compile_costs", phase::wire::FILE),
        ("wtn-zyme#phase_reduce", phase::reduce::FILE),
        ("wtn-zyme#phase_index", phase::reduce::FILE),
        ("wtn-zyme#phase_reduce_costs", phase::reduce::FILE),
        ("wtn-zyme#commit_scatter", fused::FILE),
        ("wtn-zyme#wtn_commit_scatter", fused::FILE),
        ("wtn-zyme#commit_scatter_costs", fused::FILE),
        ("wtn-zyme#epoch_batch", EPOCH_FILE),
        ("wtn-zyme#epoch_costs", EPOCH_FILE),
        ("wtn-zyme#ci_reference", columns::lookup::cache::FILE),
        ("wtn-zyme#column_plan", columns::FILE),
        ("wtn-zyme#column_batch", columns::FILE),
        ("wtn-zyme#column_costs", columns::FILE),
        ("wtn-zyme#pair_storage", columns::delta::FILE),
        ("wtn-zyme#column_costs", columns::delta::FILE),
        ("wtn-zyme#resident_costs", columns::delta::FILE),
        ("wtn-zyme#retained_page", columns::ACCESS_FILE),
        ("wtn-zyme#indexed_plan", columns::resident::FILE),
        ("wtn-zyme#indexed_batch", columns::resident::FILE),
        ("wtn-zyme#resident_costs", columns::resident::FILE),
        ("wtn-zyme#heap_costs", columns::heap::FILE),
        ("wtn-zyme#payout_positions", columns::bindings::FILE),
    ]
    .into_iter()
    .chain(phase::sweep::LINKS)
    .chain(phase::source::LINKS)
    .chain(phase::events::windows::LINKS)
    .chain(phase::events::program::LINKS)
    .chain(phase::events::matrix::LINKS)
    .chain(phase::events::snapshot::LINKS)
    .chain(phase::events::snapshot::stage::LINKS)
    .chain(phase::events::snapshot::session::LINKS)
    .chain(columns::samples::decision::LINKS)
    .chain(history::resume::LINKS)
    {
        if g.data.files.contains(file) {
            g.data.link(id, "observed_on", node);
            g.data.link(node, "measured_by", file);
        }
    }
    if let Some(rows) = g.ledger.as_ref().and_then(Value::as_array) {
        for (name, key, model, file) in history::links() {
            for row in rows {
                let Some((ticket, id)) = history::case(row, name) else {
                    continue;
                };
                g.data.nodes.insert(ticket.to_owned());
                g.data.link(key, "observed_on", ticket);
                if name == "event_pick" {
                    if let Some(parent) = row[8][0].as_str() {
                        g.data.link(ticket, "uses", parent);
                    }
                } else {
                    g.data.link(ticket, "uses", "wtn-zyme#event_recovery");
                }
                g.data
                    .link(ticket, "checked_by", &format!("wtn-zyme/{model}"));
                g.data.link(ticket, "observed_on", node);
                if history::partition(id).is_some() {
                    g.data.link(ticket, "measured_by", file);
                }
            }
        }
        for r in rows
            .iter()
            .filter(|r| r[0] == "preview_group" && r[2].is_u64())
        {
            if let (Some(name), Some(subject)) = (r[1].as_str(), r[5].as_str()) {
                g.data.nodes.insert(subject.to_owned());
                let family = format!("wtn-zyme#{name}");
                for id in &crate::plan::catalog().order {
                    if crate::plan::catalog().items[id].family == family {
                        g.data.link(id, "compiled_as", subject);
                    }
                }
                g.data.link(
                    subject,
                    "checked_by",
                    "wtn-zyme/proof/ledger/preview_group.smt2",
                );
                g.data.link(subject, "observed_on", node);
                g.data.link(subject, "measured_by", columns::group::FILE);
                if g.data.files.contains(columns::group::window::FILE)
                    && rows.iter().any(|w| {
                        w[0] == "preview_window"
                            && w[1] == name
                            && w[2] == "binding"
                            && w[3] == subject
                    })
                {
                    g.data.link(
                        subject,
                        "checked_by",
                        "wtn-zyme/proof/ledger/preview_window.smt2",
                    );
                    g.data
                        .link(subject, "measured_by", columns::group::window::FILE);
                }
                g.data.link(
                    subject,
                    "uses",
                    if r[2] == 118 {
                        "wtn-zyme#preview_group"
                    } else {
                        "wtn-zyme#checked_plan"
                    },
                );
            }
        }
        for r in rows.iter().filter(|r| r[0] == "heap" && r[1] != "summary") {
            if let Some(subject) = r[5].as_str() {
                g.data.link(subject, "measured_by", columns::heap::FILE);
            }
        }
        for r in rows
            .iter()
            .filter(|r| (r[0] == "columns" || r[0] == "resident") && r[1] != "summary")
        {
            if let (Some(id), Some(subject)) = (r[1].as_str(), r[5].as_str()) {
                g.data.nodes.insert(subject.to_owned());
                g.data.link(id, "compiled_as", subject);
                g.data.link(subject, "observed_on", node);
                if matches!(r[6].as_str(), Some("formal_find" | "formal_affected")) {
                    let layer = if r[6] == "formal_find" {
                        "index"
                    } else {
                        "delta"
                    };
                    if g.data.files.contains(columns::lookup::cache::FILE) {
                        g.data
                            .link(subject, "measured_by", columns::lookup::cache::FILE);
                        g.data.link(subject, "uses", "wtn-zyme#ci_reference");
                        g.data
                            .link(subject, "checked_by", "wtn-zyme/proof/ledger/scip.smt2");
                    }
                    for source in ["host", layer, "proof", "view"] {
                        g.data.link(
                            subject,
                            "measured_by",
                            &format!("wtn-zyme/source/src/native/duel/columns/lookup/{source}.rs"),
                        );
                    }
                    g.data
                        .link(subject, "checked_by", "wtn-zyme/proof/ledger/lookup.smt2");
                    for key in crate::plan::references(crate::plan::catalog().items[id].family) {
                        g.data.link(subject, "uses", key);
                    }
                }
                if matches!(r[6].as_str(), Some("wtn_reopen" | "flow_restore")) {
                    let layer = if r[6] == "wtn_reopen" {
                        "frames"
                    } else {
                        "feedback"
                    };
                    let source =
                        format!("wtn-zyme/source/src/native/duel/columns/restart/{layer}.rs");
                    g.data.link(subject, "measured_by", &source);
                    g.data
                        .link(subject, "checked_by", "wtn-zyme/proof/ledger/restart.smt2");
                    g.data.link(
                        subject,
                        "measured_by",
                        "wtn-zyme/source/src/native/duel/review/reopen.rs",
                    );
                    for k in crate::plan::references(crate::plan::catalog().items[id].family) {
                        g.data.link(subject, "uses", k);
                    }
                }
                if r[0] == "resident" {
                    g.data.link(subject, "uses", "wtn-zyme#indexed_plan");
                    if g.data.files.contains(columns::optimize::FILE) {
                        g.data
                            .link(subject, "checked_by", "wtn-zyme/proof/ledger/optimize.smt2");
                        g.data.link(subject, "measured_by", columns::optimize::FILE);
                        g.data.link(subject, "uses", "wtn-zyme#checked_plan");
                        g.data.link(subject, "uses", "wtn-zyme#resident_choice");
                    }
                    if !r[3].is_null() {
                        g.data.link(subject, "measured_by", columns::resident::FILE);
                        g.data.link(subject, "uses", "wtn-zyme#indexed_batch");
                    }
                } else {
                    if r.get(8).is_some() {
                        g.data.link(subject, "checked_by", columns::schedule::FILE);
                        g.data
                            .link(subject, "checked_by", crate::plan::screen::FILE);
                        g.data
                            .link(subject, "checked_by", "wtn-zyme/proof/ledger/screen.smt2");
                        if r[6] == "wtn_replay"
                            && crate::plan::catalog()
                                .items
                                .get(id)
                                .is_some_and(|item| columns::uses_positions(item.family))
                        {
                            g.data.link(subject, "uses", "wtn-zyme#payout_positions");
                        }
                    }
                    if !r[3].is_null() {
                        g.data.link(subject, "measured_by", columns::FILE);
                    }
                    g.data.link(
                        subject,
                        "uses",
                        if r[8][0] == 110 {
                            "wtn-zyme#indexed_plan"
                        } else {
                            "wtn-zyme#column_batch"
                        },
                    );
                }
            }
        }
    }
    for path in [
        "ci/ledger-pairs.sh",
        "ci/lookup.sh",
        "src/actions/index.rs",
        "proof/ledger/scip.smt2",
        "source/src/native/duel/columns/lookup/cache/proof.rs",
        "ci/lookup.json",
        "proof/ledger/lookup.smt2",
        "source/src/native/duel/columns/lookup.rs",
        "source/src/native/duel/columns/schema.rs",
        "source/src/native/duel/columns/samples.rs",
        "source/src/native/duel/columns/program.rs",
        "source/src/native/duel/columns/access/pages.rs",
        "source/src/native/octets/retained.rs",
        "proof/ledger/retained_page.smt2",
        "proof/ledger/indexed.smt2",
        "proof/ledger/heap.smt2",
        "proof/ledger/positions.smt2",
        "proof/ledger/restart.smt2",
        "source/src/native/duel/columns/restart.rs",
        "source/src/native/duel/review/reopen.rs",
        "src/octets/payouts.rs",
        "source/src/native/octets/retained/positions.rs",
        "source/src/native/duel/columns/bindings/proof.rs",
        "source/src/native/duel/columns/bindings/usage.rs",
        "src/agent/context/tasks/bundle/stream/columns/indexed/keys.rs",
        "source/examples/zyme-heap.rs",
        "perf/src/meter.rs",
        "src/agent/context/tasks/bundle/stream/columns/indexed.rs",
        "source/examples/zyme-meter.rs",
        "src/agent/context/tasks/bundle/stream/columns.rs",
        "proof/ledger/columns.smt2",
        "source/src/native/duel/scale.rs",
        "source/src/native/duel/scale/build.rs",
        "proof/ledger/scale.smt2",
        "proof/ledger/scatter.smt2",
        "proof/ledger/Tickets.smt2",
        phase::layout::PROOF.0,
        phase::pack::PROOF.0,
        phase::wire::PROOF.0,
        phase::reduce::PROOF.0,
        "bridge/src/native/matched/phase/reduction.rs",
        "bridge/src/native/projection.rs",
        "src/book/phase/reduce.rs",
        "src/book/phase/reduce/tests.rs",
        "source/src/native/duel/phase/reduce/tests.rs",
        "src/book/phase/pack/stream.rs",
        "src/book/phase/pack/wire_tests.rs",
        "src/book/phase/residual.rs",
        "source/examples/zyme-heap/wire.rs",
        "src/book/phase/pack.rs",
        "src/book/phase/pack/tests.rs",
        columns::delta::PROOF.0,
        columns::group::PROOF.0,
        columns::group::window::PROOF.0,
        "src/agent/context/tasks/bundle/stream/columns/indexed/canonical.rs",
        "src/agent/context/tasks/bundle/stream/columns/indexed/decoder.rs",
        "src/agent/context/tasks/bundle/stream/columns/indexed/stage.rs",
        "tests/capabilities/window.rs",
        "source/src/native/duel/columns/group/compile.rs",
        "source/src/native/duel/columns/group/tests.rs",
        "src/agent/context/tasks/bundle/stream/columns/indexed/group.rs",
        "tests/capabilities/group.rs",
        phase::events::PROOF.0,
        phase::events::recovery::PROOF.0,
        history::PROOF.0,
        history::PICK_PROOF.0,
        "src/book/fused/history/pick.rs",
        crate::change::MODEL.0,
        "ci/route/push.rs",
        "source/src/change.rs",
        "source/src/change/tests.rs",
        "src/book/fused/history.rs",
        "bridge/src/native/matched/phase/history.rs",
        "bridge/src/native/matched/phase/events/tests/history.rs",
        "tests/capabilities/event_history.rs",
        "source/src/native/duel/phase/events/recovery/history/tests.rs",
        "src/book/fused/recovery.rs",
        "bridge/src/native/matched/phase/observe.rs",
        "bridge/src/native/guard.rs",
        "tests/capabilities/event_recovery.rs",
        "bridge/src/native/matched/phase/events/tests/recovery.rs",
        "source/src/native/duel/phase/events/recovery/proof.rs",
        "source/src/native/duel/phase/events/corpus.rs",
        "source/src/native/duel/phase/events/tests.rs",
        "src/book/fused/events.rs",
        "src/target.rs",
        "streams/target.json",
        "bridge/src/native/matched/phase/events.rs",
        "bridge/src/judgment.rs",
        "ecosystem/equivalence/replay.rs",
        "bridge/src/native/matched/phase/events/tests.rs",
        "ecosystem/equivalence/cases.json",
        "ecosystem/equivalence/receipts.json",
        "ecosystem/equivalence/protocol.json",
        phase::commit::PROOF.0,
        "source/src/native/duel/phase/commit/tests.rs",
        "source/src/native/duel/phase/lifecycle.rs",
        "bridge/src/native/matched/scatter/commit/tests/phases.rs",
        "ecosystem/equivalence/boundaries.json",
        phase::PROOF.0,
        "src/book/phase.rs",
        "src/book/phase/tests.rs",
        "bridge/src/native/matched/phase.rs",
        "source/src/native/duel/phase/fixture.rs",
        "source/src/native/duel/phase/tests.rs",
        "tests/capabilities/phase.rs",
        "proof/ledger/fused.smt2",
        "proof/ledger/epochs.smt2",
        "source/src/native/duel/epochs/image.rs",
        "source/src/native/duel/epochs/fixture.rs",
        "source/src/native/duel/epochs/worker.rs",
        "src/isolate/batch.rs",
        "src/book/fused.rs",
        "src/agent/commit.rs",
        "src/book/post/input.rs",
        "bridge/src/native/matched/scatter/commit.rs",
        "source/src/native/duel/fused/run.rs",
        "source/src/native/duel/fused/controls.rs",
        "src/recovery/tickets.rs",
        "bridge/src/native/matched/scatter.rs",
        "src/book/scatter.rs",
        "bridge/src/native/matched.rs",
        "bridge/src/native/matched/fold/gather.rs",
        "src/book/held.rs",
        "source/src/native/duel.rs",
        "source/src/native/duel/receipt/wire.rs",
    ]
    .into_iter()
    .chain(phase::sweep::paths())
    .chain(phase::source::PATHS)
    .chain(phase::matrix::PATHS)
    .chain(phase::events::windows::PATHS)
    .chain(phase::events::program::PATHS)
    .chain(phase::events::matrix::PATHS)
    .chain(phase::events::snapshot::paths())
    .chain(history::resume::PATHS)
    {
        let file = format!("wtn-zyme/{path}");
        if g.data.files.contains(&file) {
            g.data.link(node, "measured_by", &file);
        }
    }
}
