use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let plan = "commit_window_program";
    let host = "wtn_commit_window_program";
    let costs = "event_program_costs";
    g.add(1790,plan,Wire(64),"atomic typed event append with bounded run directory poststate ordered phase_counts without expanded ranges")?;
    g.add(1791,host,Bridge(131,3),"WTN submitted exact program retained read approval preimage no retry after uncertain receipt")?;
    g.add(1792,costs,Contract,"paired WTN add snapshot and 128 against 131 shared measurements compile nanoseconds peak RSS frame bytes")?;
    g.link("task_graph", Offers, plan)?;
    g.link("wtn", Offers, host)?;
    g.link(host, Uses, plan)?;
    g.link(plan, Uses, "phase_program")?;
    g.link(plan, Uses, "lower_events")?;
    g.link(plan, Requires, "pure_runtime")?;
    g.link(plan, Alternative, "commit_windows")?;
    g.link(costs, Uses, "event_windows_costs")?;
    g.link("event_resume", Uses, plan)?;
    g.link("event_recovery", Uses, plan)?;
    g.link(host, Offers, "wtn_event_recovery")?;
    g.link(host, Offers, "wtn_window_history")?;
    for key in ["host_authority", "verify_before_commit", "exact_ledger"] {
        g.link(host, Requires, key)?;
    }
    for key in [plan, host] {
        g.link(key, MeasuredBy, costs)?;
        g.link(key, Requires, "bounded_context")?;
        g.link(key, Excludes, "implicit_write")?;
        g.link(key, Excludes, "retry_uncertain_write")?;
    }
    let inputs = [
        (1793, "src/book/phase/batch/runs/directory.rs"),
        (1794, "proof/ledger/event_program.smt2"),
        (
            1795,
            "bridge/src/native/matched/phase/events/tests/program.rs",
        ),
        (1796, "source/src/native/duel/phase/events/program.rs"),
        (
            1797,
            "src/agent/context/calls/policy/tranche/phase/program.rs",
        ),
        (1798, "tests/capabilities/phase/commit.rs"),
        (1799, "source/src/native/duel/receipt/wire.rs"),
    ];
    for (id, path) in inputs {
        g.add(
            id,
            path,
            Check,
            "bound window program exact event bytes atomic result and scoped history",
        )?;
    }
    for file in inputs.map(|(_, p)| p).into_iter().chain([
        "src/book/fused.rs",
        "src/book/fused/events.rs",
        "src/book/fused/windows.rs",
        "src/book/fused/recovery.rs",
        "src/book/fused/history.rs",
        "src/book/fused/history/resume.rs",
        "src/book/post.rs",
        "src/book/phase/batch.rs",
        "src/book/phase/batch/runs.rs",
        "src/book/phase/batch/runs/cursor.rs",
        "src/main.rs",
        "bridge/protocol.json",
        "bridge/src/main.rs",
        "bridge/src/native/matched/phase/events.rs",
        "bridge/src/native/matched/phase/events/tests.rs",
        "bridge/src/native/matched/phase/events/tests/windows.rs",
        "bridge/src/native/matched/phase/events/tests/resume.rs",
        "src/agent/context/calls/capabilities/query/show/history.rs",
        "src/agent/context/calls/capabilities/query/show/streaming.rs",
        "src/agent/context/calls/policy/tranche/phase.rs",
        "tests/capabilities/phase.rs",
        "tests/capabilities/event_resume.rs",
        "source/examples/zyme-meter.rs",
        "source/src/native.rs",
        "source/src/native/duel.rs",
        "source/src/native/duel/receipt.rs",
        "source/src/native/duel/columns.rs",
        "source/src/native/duel/columns/delta.rs",
        "source/src/native/duel/links.rs",
        "source/src/native/duel/phase/events.rs",
        "source/src/native/duel/phase/events/corpus.rs",
        "source/src/native/duel/phase/events/corpus/fixture.rs",
        "source/src/native/duel/phase/events/windows.rs",
        "source/src/native/duel/columns/samples.rs",
        "source/src/native/duel/columns/schema.rs",
        "source/src/plan/work/request.rs",
        "source/src/query/api.rs",
        "source/src/query/api/native.rs",
    ]) {
        for k in [plan, host, costs] {
            g.link(k, CheckedBy, file)?;
        }
    }
    Ok(())
}
