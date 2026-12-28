use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let plan = "event_recovery";
    let host = "wtn_event_recovery";
    let cost = "event_recovery_costs";
    g.add(
        1590,
        plan,
        Wire(64),
        "lost reply event recovery ticket approved cut join batch revision 117",
    )?;
    g.add(
        1591,
        host,
        Bridge(117, 0),
        "WTN uncertain commit read only observed prefix ledger bytes later append no retry",
    )?;
    g.add(1592,cost,Contract,"event recovery same approved windows paired independent versus joined peak calls time proof")?;
    g.link("task_graph", Offers, plan)?;
    g.link("wtn", Offers, host)?;
    g.link(plan, Uses, "commit_events")?;
    g.link(plan, Requires, "pure_runtime")?;
    g.link("wtn_commit_events", Offers, host)?;
    g.link(host, Uses, plan)?;
    g.link(host, Uses, "reconcile")?;
    for r in ["host_authority", "exact_ledger", "verify_before_commit"] {
        g.link(host, Requires, r)?;
    }
    for k in [plan, host] {
        g.link(k, MeasuredBy, cost)?;
        g.link(k, Requires, "bounded_context")?;
        g.link(k, Excludes, "implicit_write")?;
        g.link(k, Excludes, "retry_uncertain_write")?;
    }
    let checks = [
        (1593, "src/book/fused/recovery.rs"),
        (1594, "bridge/src/native/matched/phase/observe.rs"),
        (1595, "bridge/src/native/guard.rs"),
        (1596, "tests/capabilities/event_recovery.rs"),
        (
            1597,
            "bridge/src/native/matched/phase/events/tests/recovery.rs",
        ),
        (1598, "source/src/native/duel/phase/events/recovery.rs"),
        (1599, "proof/ledger/event_recovery.smt2"),
        (
            1600,
            "source/src/native/duel/phase/events/recovery/proof.rs",
        ),
    ];
    for (id, file) in checks {
        g.add(
            id,
            file,
            Check,
            "event receipt read scope locked byte cut comparison",
        )?;
    }
    for file in checks.into_iter().map(|(_, path)| path).chain([
        "src/book/post.rs",
        "src/book/fused/events.rs",
        "source/src/native/duel/phase/events.rs",
        "source/src/native/duel/phase/events/corpus.rs",
        "source/examples/zyme-meter.rs",
    ]) {
        for k in [plan, host, cost] {
            g.link(k, CheckedBy, file)?;
        }
    }
    Ok(())
}
