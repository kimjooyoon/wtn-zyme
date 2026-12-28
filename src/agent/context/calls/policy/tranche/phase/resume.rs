use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let plan = "event_resume";
    let host = "wtn_window_history";
    let cost = "event_resume_costs";
    g.add(1760,plan,Wire(64),"save restart resume interrupted event poststate windows lost reply counts read recipe exact grant")?;
    g.add(
        1761,
        host,
        Bridge(120, 0),
        "WTN read historical window counts full selected after later appends bounded one pass",
    )?;
    g.add(
        1762,
        cost,
        Contract,
        "resume WTN snapshot prefixes vs final ledger grouped read elapsed time peak memory",
    )?;
    g.link("task_graph", Offers, plan)?;
    g.link("wtn", Offers, host)?;
    for key in ["commit_events", "commit_windows", "event_recovery"] {
        g.link(key, Offers, plan)?;
    }
    for key in ["event_history", "event_recovery", "phase_batch"] {
        g.link(plan, Uses, key)?;
    }
    g.link(plan, Requires, "pure_runtime")?;
    for key in [plan, "wtn_event_history", "wtn_event_pick"] {
        g.link(host, Uses, key)?;
    }
    for key in ["host_authority", "exact_ledger", "verify_before_commit"] {
        g.link(host, Requires, key)?;
    }
    for key in [host, plan] {
        g.link(key, Requires, "bounded_context")?;
        g.link(key, Excludes, "implicit_write")?;
        g.link(key, Excludes, "retry_uncertain_write")?;
        g.link(key, MeasuredBy, cost)?;
    }
    let paths = [
        (1763, "src/book/fused/history/resume.rs"),
        (
            1764,
            "bridge/src/native/matched/phase/events/tests/resume.rs",
        ),
        (1765, "proof/ledger/event_resume.smt2"),
        (
            1766,
            "source/src/native/duel/phase/events/recovery/history/resume.rs",
        ),
        (
            1767,
            "src/agent/context/calls/policy/tranche/phase/resume.rs",
        ),
        (1768, "tests/capabilities/event_resume.rs"),
    ];
    for (id, path) in paths {
        g.add(
            id,
            path,
            Check,
            "reconstruct sealed view after restart at an approved ledger prefix",
        )?;
    }
    for path in paths.map(|p| p.1).into_iter().chain([
        "src/book/fused/history.rs",
        "src/book/fused/history/pick.rs",
        "src/book/fused/recovery.rs",
        "src/book/fused/windows.rs",
        "src/book/phase.rs",
        "src/book/post.rs",
        "src/agent/context/calls/capabilities/query/show/history.rs",
        "src/agent/context/calls/policy/tranche/phase.rs",
        "tests/capabilities/event_history.rs",
        "bridge/protocol.json",
        "bridge/src/native/matched/phase/history.rs",
        "bridge/src/native/matched/phase/events/tests.rs",
        "bridge/src/native/matched/phase/events/tests/windows.rs",
        "bridge/src/native/guard.rs",
        "source/examples/zyme-meter.rs",
        "source/src/native.rs",
        "source/src/native/duel.rs",
        "source/src/native/duel/phase/events.rs",
        "source/src/native/duel/phase/events/corpus.rs",
        "source/src/native/duel/phase/events/recovery.rs",
        "source/src/native/duel/phase/events/recovery/history.rs",
        "source/src/native/duel/phase/events/recovery/history/trial.rs",
        "source/src/native/duel/phase/events/windows.rs",
        "source/src/native/duel/links.rs",
        "source/src/native/duel/columns/samples.rs",
        "source/src/native/duel/columns/schema.rs",
        "source/src/plan/work/request.rs",
        "source/src/query/api.rs",
        "source/src/query/api/native.rs",
    ]) {
        for key in [plan, host, cost] {
            g.link(key, CheckedBy, path)?;
        }
    }
    Ok(())
}
