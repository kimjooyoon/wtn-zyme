use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let plan = "phase_scan";
    let host = "wtn_phase_snapshot";
    let costs = "phase_costs";
    g.add(
        1510,
        plan,
        Wire(64),
        "claim phases phase_counts phase_runs range stride multiplicity snapshot ordered compact",
    )?;
    g.add(
        1511,
        host,
        Bridge(112, 0),
        "wtn snapshot claim status missing cancelled paid granted range exact revision",
    )?;
    g.add(
        1512,
        costs,
        Contract,
        "phase snapshot WTN direct paired time memory frame volume oracle",
    )?;
    g.link("task_graph", Offers, plan)?;
    g.link("wtn", Offers, host)?;
    g.link(host, Uses, plan)?;
    g.link(host, Requires, "host_authority")?;
    g.link(plan, Requires, "pure_runtime")?;
    for key in [plan, host] {
        g.link(key, MeasuredBy, costs)?;
        g.link(key, Requires, "bounded_context")?;
        g.link(key, Excludes, "implicit_write")?;
        g.link(key, Excludes, "retry_uncertain_write")?;
    }
    for (id, path) in [
        (1513, "src/book/phase.rs"),
        (1514, "src/book/phase/tests.rs"),
        (1515, "bridge/src/native/matched/phase.rs"),
        (1516, "proof/ledger/phase_scan.smt2"),
        (1517, "source/src/native/duel/phase.rs"),
        (1518, "tests/capabilities/phase.rs"),
    ] {
        g.add(id, path, Check, "phase snapshot proof parity and bounds")?;
        for key in [plan, host, costs] {
            g.link(key, CheckedBy, path)?;
        }
    }
    let plan = "commit_phases";
    let host = "wtn_commit_phases";
    let costs = "phase_commit_costs";
    g.add(
        1520,
        plan,
        Wire(64),
        "compile pinned ordered event writes phase counts queries stride claims status poststate",
    )?;
    g.add(
        1521,
        host,
        Bridge(113, 3),
        "wtn retained add snapshot exact scope atomic phase commit one submission no retry",
    )?;
    g.add(
        1522,
        costs,
        Contract,
        "direct paired WTN add snapshot split commit phases memory peak holdout",
    )?;
    g.link("task_graph", Offers, plan)?;
    g.link("wtn", Offers, host)?;
    g.link(plan, Uses, "phase_scan")?;
    g.link(plan, Uses, "plan_writes")?;
    g.link(plan, Requires, "pure_runtime")?;
    g.link(host, Uses, plan)?;
    for k in ["host_authority", "verify_before_commit", "exact_ledger"] {
        g.link(host, Requires, k)?;
    }
    for k in [plan, host] {
        g.link(k, MeasuredBy, costs)?;
        g.link(k, Requires, "bounded_context")?;
        g.link(k, Excludes, "implicit_write")?;
        g.link(k, Excludes, "retry_uncertain_write")?;
    }
    let checks = [
        (1523, "proof/ledger/phase_commit.smt2"),
        (
            1524,
            "bridge/src/native/matched/scatter/commit/tests/phases.rs",
        ),
        (1525, "source/src/native/duel/phase/commit.rs"),
        (1526, "source/src/native/duel/phase/lifecycle.rs"),
        (1527, "source/src/native/duel/phase/commit/tests.rs"),
    ];
    for (id, path) in checks {
        g.add(id, path, Check, "retained phase authorization and replay")?;
    }
    for path in checks.into_iter().map(|(_, s)| s).chain([
        "src/book/fused.rs",
        "src/book/phase.rs",
        "bridge/src/native/matched/scatter/commit.rs",
        "tests/capabilities/phase.rs",
        "src/agent/commit.rs",
        "src/main.rs",
        "tests/capabilities/fused.rs",
    ]) {
        for k in [plan, host, costs] {
            g.link(k, CheckedBy, path)?;
        }
    }
    attach_events(g)
}

fn attach_events(g: &mut Graph) -> R<()> {
    let plan = "commit_events";
    let host = "wtn_commit_events";
    let costs = "event_commit_costs";
    g.add(
        1530,
        plan,
        Wire(64),
        "typed target transactions DAG commands statements compile precondition exact phases day",
    )?;
    g.add(
        1531,
        host,
        Bridge(114, 3),
        "wtn exact typed events batch atomic retained status independently approved bytes revision",
    )?;
    g.add(
        1532,
        costs,
        Contract,
        "WTN lifecycle acceptance statement failure proof phases add snapshot holdout direct",
    )?;
    g.link("task_graph", Offers, plan)?;
    g.link("wtn", Offers, host)?;
    for key in ["phase_scan", "lower_events"] {
        g.link(plan, Uses, key)?;
    }
    g.link(plan, Requires, "pure_runtime")?;
    g.link(plan, Alternative, "commit_phases")?;
    g.link(host, Uses, plan)?;
    for key in ["host_authority", "verify_before_commit", "exact_ledger"] {
        g.link(host, Requires, key)?;
    }
    for k in [plan, host] {
        g.link(k, MeasuredBy, costs)?;
        g.link(k, Requires, "bounded_context")?;
        g.link(k, Excludes, "implicit_write")?;
        g.link(k, Excludes, "retry_uncertain_write")?;
    }
    let checks = [
        (1533, "proof/ledger/event_commit.smt2"),
        (1540, "bridge/src/judgment.rs"),
        (1534, "src/book/fused/events.rs"),
        (1535, "bridge/src/native/matched/phase/events.rs"),
        (1536, "bridge/src/native/matched/phase/events/tests.rs"),
        (1537, "source/src/native/duel/phase/events.rs"),
        (1538, "source/src/native/duel/phase/events/corpus.rs"),
        (1539, "source/src/native/duel/phase/events/tests.rs"),
    ];
    for (id, path) in checks {
        g.add(
            id,
            path,
            Check,
            "WTN exact event batch approval atomic replay",
        )?;
    }
    for path in checks.into_iter().map(|(_, path)| path).chain([
        "src/book/fused.rs",
        "src/book/phase.rs",
        "src/main.rs",
        "src/agent/commit.rs",
        "tests/capabilities/phase.rs",
        "source/src/native/duel/phase/lifecycle.rs",
    ]) {
        for key in [plan, host, costs] {
            g.link(key, CheckedBy, path)?;
        }
    }
    Ok(())
}
