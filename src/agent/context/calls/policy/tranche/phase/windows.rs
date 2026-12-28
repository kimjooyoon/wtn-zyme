use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let plan = "commit_windows";
    let host = "wtn_commit_windows";
    let costs = "event_windows_costs";
    g.add(1750,plan,Wire(64),"compile typed event writes poststate phase_counts overlapping ranges variable width window batch")?;
    g.add(
        1751,
        host,
        Bridge(128, 3),
        "WTN approved atomic add retained snapshot ordered counts scoped poststate one submission",
    )?;
    g.add(
        1752,
        costs,
        Contract,
        "WTN add snapshot commit windows train holdout paired latency memory lookup cost",
    )?;
    g.link("task_graph", Offers, plan)?;
    g.link("wtn", Offers, host)?;
    g.link(host, Uses, plan)?;
    g.link(plan, Uses, "phase_batch")?;
    g.link(plan, Uses, "lower_events")?;
    g.link(plan, Requires, "pure_runtime")?;
    g.link(plan, Alternative, "commit_events")?;
    g.link("event_recovery", Uses, plan)?;
    g.link(host, Offers, "wtn_event_recovery")?;
    for k in ["host_authority", "verify_before_commit", "exact_ledger"] {
        g.link(host, Requires, k)?;
    }
    for key in [plan, host] {
        g.link(key, MeasuredBy, costs)?;
        g.link(key, Requires, "bounded_context")?;
        g.link(key, Excludes, "implicit_write")?;
        g.link(key, Excludes, "retry_uncertain_write")?;
    }
    let owned = [
        (1753, "src/book/fused/windows.rs"),
        (1754, "proof/ledger/event_windows.smt2"),
        (
            1755,
            "bridge/src/native/matched/phase/events/tests/windows.rs",
        ),
        (1756, "source/src/native/duel/phase/events/windows.rs"),
        (
            1757,
            "src/agent/context/calls/policy/tranche/phase/windows.rs",
        ),
        (1758, "tests/capabilities/phase/windows.rs"),
        (
            1759,
            "source/src/native/duel/phase/events/corpus/fixture.rs",
        ),
    ];
    for (id, file) in owned {
        g.add(
            id,
            file,
            Check,
            "event approval retained window query oracle",
        )?;
    }
    for file in owned.map(|(_, path)| path).into_iter().chain([
        "src/book/fused.rs",
        "src/book/fused/events.rs",
        "src/book/fused/recovery.rs",
        "src/book/post.rs",
        "src/book/phase/batch.rs",
        "src/book/phase/sweep.rs",
        "src/main.rs",
        "bridge/protocol.json",
        "bridge/src/main.rs",
        "bridge/src/native/matched/phase/events.rs",
        "bridge/src/native/matched/phase/events/tests.rs",
        "bridge/src/native/matched/phase/events/tests/recovery.rs",
        "bridge/src/native/matched/phase/sweep.rs",
        "src/agent/context/calls/capabilities/query/show/history.rs",
        "src/agent/context/calls/capabilities/query/show/streaming.rs",
        "src/agent/context/calls/policy/tranche/phase.rs",
        "tests/capabilities/phase.rs",
        "source/src/native.rs",
        "source/examples/zyme-meter.rs",
        "source/src/native/duel.rs",
        "source/src/native/duel/links.rs",
        "source/src/native/duel/phase/events.rs",
        "source/src/native/duel/phase/events/corpus.rs",
        "source/src/native/duel/phase/sweep/batch.rs",
        "source/src/native/duel/columns/samples.rs",
        "source/src/native/duel/columns/schema.rs",
        "source/src/plan/work/request.rs",
        "source/src/query/api.rs",
        "source/src/query/api/native.rs",
    ]) {
        for key in [plan, host, costs] {
            g.link(key, CheckedBy, file)?;
        }
    }
    Ok(())
}
