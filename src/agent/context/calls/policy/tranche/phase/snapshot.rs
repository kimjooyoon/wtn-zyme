use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let [plan, prep, host, costs] = [
        "commit_snapshot",
        "snapshot_prepare",
        "wtn_commit_snapshot",
        "event_snapshot_costs",
    ];
    g.add(1940,plan,Wire(64),"WTN append events then phase_counts phases phase_runs from snapshot source ordered duplicates arbitrary IDs")?;
    g.add(1941,prep,Wire(64),"prepare snapshot recovery quote read ticket before write writing recover lost view without resubmission")?;
    g.add(1942,host,Bridge(142,3),"approved events and poststate snapshot under same retained revision and full logical read grant")?;
    g.add(
        1943,
        costs,
        Contract,
        "WTN add snapshot event source paired commit memory latency history and exact bytes",
    )?;
    g.link("phase_source", Offers, plan)?;
    g.link(plan, Uses, "phase_source")?;
    g.link(plan, Uses, "lower_events")?;
    g.link(plan, Offers, prep)?;
    g.link(prep, Uses, plan)?;
    g.link(prep, Uses, "event_resume")?;
    g.link("event_recovery", Uses, plan)?;
    g.link("wtn", Offers, host)?;
    g.link(host, Uses, plan)?;
    g.link(host, Offers, "wtn_event_recovery")?;
    g.link(host, Offers, "wtn_window_history")?;
    g.link(costs, Uses, "phase_source_costs")?;
    g.link(costs, Uses, "event_matrix_costs")?;
    for k in ["host_authority", "verify_before_commit", "exact_ledger"] {
        g.link(host, Requires, k)?;
    }
    for k in [plan, prep] {
        g.link("task_graph", Offers, k)?;
        g.link(k, Requires, "pure_runtime")?;
    }
    for k in [plan, prep, host] {
        g.link(k, MeasuredBy, costs)?;
        g.link(k, Requires, "bounded_context")?;
        g.link(k, Excludes, "implicit_write")?;
        g.link(k, Excludes, "retry_uncertain_write")?;
    }
    let stage = "snapshot_stage";
    let meter = "event_stage_costs";
    g.add(
        1960,
        stage,
        Wire(64),
        "compile once snapshot recovery host grants save before write frame release stream exact LF binary",
    )?;
    g.add(
        1961,
        meter,
        Contract,
        "compile prepare release heap memory paired compare cost evidence latency saved cut commit original WTN add snapshot",
    )?;
    g.link(prep, Offers, stage)?;
    g.link(stage, Uses, prep)?;
    g.link(stage, Uses, plan)?;
    g.link(stage, MeasuredBy, meter)?;
    g.link(stage, Requires, "host_authority")?;
    g.link(stage, Requires, "verify_before_commit")?;
    g.link(stage, Excludes, "implicit_write")?;
    g.link(stage, Excludes, "retry_uncertain_write")?;
    g.link(meter, Uses, costs)?;
    g.link(costs, Offers, meter)?;
    let new_files = [
        "src/book/fused/snapshot/stage.rs",
        "src/book/phase/source/stream.rs",
        "tests/capabilities/phase/stage.rs",
        "proof/ledger/event_stage.smt2",
        "source/src/native/duel/phase/events/snapshot/stage.rs",
        "source/examples/zyme-heap/stage.rs",
    ];
    for (id, f) in (1962..).zip(new_files) {
        g.add(
            id,
            f,
            Check,
            "snapshot single compilation and independent release guards",
        )?;
        for k in [stage, meter] {
            g.link(k, CheckedBy, f)?;
        }
    }
    let paths = [
        "src/book/fused/snapshot.rs",
        "bridge/src/native/matched/phase/events/tests/snapshot.rs",
        "proof/ledger/event_snapshot.smt2",
        "source/src/native/duel/phase/events/snapshot.rs",
        "source/src/native/duel/phase/events/snapshot/fixture.rs",
        "src/agent/context/calls/policy/tranche/phase/snapshot.rs",
        "src/agent/context/calls/capabilities/query/show/history/snapshot.rs",
        "tests/capabilities/phase/snapshot.rs",
        "source/src/native/duel/rules.rs",
    ];
    for (id, f) in (1944..).zip(paths) {
        g.add(
            id,
            f,
            Check,
            "event snapshot read commit grant and retained replay",
        )?;
    }
    for f in paths.into_iter().chain([
        "src/book/phase.rs",
        "src/book/phase/source.rs",
        "src/book/phase/render.rs",
        "src/book/fused.rs",
        "src/book/fused/events.rs",
        "src/book/fused/recovery.rs",
        "src/book/fused/history.rs",
        "src/book/fused/history/resume.rs",
        "src/book/post.rs",
        "proof/ledger/phase_source.smt2",
        "src/main.rs",
        "src/agent/context/tasks.rs",
        "src/agent/context/calls/policy/tranche/phase.rs",
        "src/agent/context/calls/capabilities/query/show/history.rs",
        "src/agent/context/calls/capabilities/query/show/streaming.rs",
        "bridge/protocol.json",
        "bridge/src/main.rs",
        "bridge/src/native/matched/phase/events.rs",
        "bridge/src/native/matched/phase/events/tests.rs",
        "bridge/src/native/matched/phase/events/tests/windows.rs",
        "bridge/src/native/matched/phase/history.rs",
        "source/examples/zyme-meter.rs",
        "source/examples/zyme-heap.rs",
        "source/src/native.rs",
        "source/src/native/duel.rs",
        "source/src/native/duel/links.rs",
        "source/src/native/duel/phase.rs",
        "source/src/native/duel/phase/events.rs",
        "source/src/native/duel/phase/events/corpus/fixture.rs",
        "source/src/native/duel/columns/schema.rs",
        "source/src/native/duel/columns/samples.rs",
        "source/src/plan/work/request.rs",
        "source/src/query/api.rs",
        "source/src/query/api/native.rs",
        "tests/capabilities/phase.rs",
    ]) {
        for k in [plan, prep, host, costs, stage, meter] {
            g.link(k, CheckedBy, f)?;
        }
    }
    Ok(())
}
