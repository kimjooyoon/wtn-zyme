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
    let pick = "event_pick";
    let native = "wtn_event_pick";
    let costs = "event_pick_costs";
    g.add(1645,pick,Wire(64),"selected historical phases saved ticket last sparse ordered subset index bitmap ranges ordinal temporal after recovery")?;
    g.add(
        1646,
        native,
        Bridge(121, 0),
        "WTN ledger selected windows private grant entire audit no retry no acknowledgment",
    )?;
    g.add(
        1647,
        costs,
        Contract,
        "WTN prefix snapshot exact ordinal selection max memory time train holdout",
    )?;
    for (root, op) in [("task_graph", pick), (plan, pick), ("wtn", native)] {
        g.link(root, Offers, op)?;
    }
    let prefix = "event_pick_prefix";
    g.add(1651,prefix,Wire(64),"select one time or many by ordinal from retained 120 ledger code binary prefix no ticket replay")?;
    g.link(pick, Offers, prefix)?;
    g.link(prefix, Uses, pick)?;
    g.link(prefix, Requires, "pure_runtime")?;
    g.link(prefix, CheckedBy, "src/main.rs")?;
    g.link(pick, Uses, plan)?;
    g.link(pick, Requires, "pure_runtime")?;
    g.link(native, Uses, pick)?;
    g.link(native, Uses, host)?;
    for rule in ["host_authority", "exact_ledger", "verify_before_commit"] {
        g.link(native, Requires, rule)?;
    }
    for k in [pick, native, prefix] {
        g.link(k, MeasuredBy, costs)?;
        g.link(k, Requires, "bounded_context")?;
        g.link(k, Excludes, "implicit_write")?;
        g.link(k, Excludes, "retry_uncertain_write")?;
    }
    let extra = [
        (1648, "src/book/fused/history/pick.rs"),
        (1649, "proof/ledger/event_pick.smt2"),
        (
            1650,
            "source/src/native/duel/phase/events/recovery/history/trial.rs",
        ),
        (1652, "bridge/src/main.rs"),
        (1653, "bridge/protocol.json"),
        (1654, "source/src/native/duel/links.rs"),
        (1655, "source/src/native/duel.rs"),
    ];
    for (i, p) in extra {
        g.add(
            i,
            p,
            Check,
            "selection binding canonical minimum representation ordered filter oracle",
        )?;
    }
    for file in checks.into_iter().chain(extra).map(|t| t.1).chain([
        "src/book/post.rs",
        "src/book/fused/recovery.rs",
        "src/book/phase.rs",
        "source/examples/zyme-meter.rs",
        "source/src/native/duel/phase/events.rs",
        "source/src/plan/work/request.rs",
        "source/src/query/api.rs",
        "source/src/query/api/native.rs",
        "source/src/native.rs",
        "source/src/native/duel/columns/samples.rs",
        "source/src/native/duel/columns/schema.rs",
    ]) {
        for node in [pick, native, costs, prefix] {
            g.link(node, CheckedBy, file)?;
        }
    }
    g.link(host, CheckedBy, extra[2].1)?;
    g.link(cost, CheckedBy, extra[2].1)?;
    Ok(())
}
