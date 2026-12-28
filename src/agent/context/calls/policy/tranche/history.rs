use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let plan = "event_history";
    let host = "wtn_event_history";
    let cost = "event_history_costs";
    g.add(1621,plan,Wire(64),"historical snapshot after lost response temporal ordered read approved event recovery ticket 120")?;
    g.add(1622,host,Bridge(120,0),"WTN ledger recover historical phases at approved appends pinned head never retry no acknowledgment")?;
    g.add(
        1623,
        cost,
        Contract,
        "ordered WTN prefix snapshots vs single pass final file time memory proof",
    )?;
    g.link("task_graph", Offers, plan)?;
    g.link("event_recovery", Offers, plan)?;
    g.link("wtn", Offers, host)?;
    g.link(plan, Uses, "event_recovery")?;
    g.link(plan, Uses, "phase_scan")?;
    g.link(host, Uses, plan)?;
    g.link(host, Uses, "wtn_event_recovery")?;
    g.link(plan, Requires, "pure_runtime")?;
    for rule in ["host_authority", "exact_ledger", "verify_before_commit"] {
        g.link(host, Requires, rule)?;
    }
    for node in [plan, host] {
        g.link(node, MeasuredBy, cost)?;
        g.link(node, Requires, "bounded_context")?;
        g.link(node, Excludes, "implicit_write")?;
        g.link(node, Excludes, "retry_uncertain_write")?;
    }
    let checks = [
        (1624, "src/book/fused/history.rs"),
        (1625, "bridge/src/native/matched/phase/history.rs"),
        (1626, "tests/capabilities/event_history.rs"),
        (
            1627,
            "bridge/src/native/matched/phase/events/tests/history.rs",
        ),
        (1628, "proof/ledger/event_history.smt2"),
        (
            1629,
            "source/src/native/duel/phase/events/recovery/history.rs",
        ),
        (
            1630,
            "source/src/native/duel/phase/events/recovery/history/tests.rs",
        ),
        (
            1631,
            "src/agent/context/calls/capabilities/query/show/history.rs",
        ),
    ];
    for (id, path) in checks {
        g.add(
            id,
            path,
            Check,
            "verified historical phase projection approved cuts",
        )?;
    }
    for path in checks.into_iter().map(|p| p.1).chain([
        "src/book/fused/recovery.rs",
        "src/book/fused/events.rs",
        "src/book/phase.rs",
        "src/book/post.rs",
        "bridge/src/native/guard.rs",
        "source/src/native/duel/phase/events/corpus.rs",
        "source/src/native/duel/phase/events/recovery.rs",
        "source/examples/zyme-meter.rs",
    ]) {
        for k in [host, plan, cost] {
            g.link(k, CheckedBy, path)?;
        }
    }
    Ok(())
}
