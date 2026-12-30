use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let plan = "phase_reduce";
    let host = "phase_index";
    let cost = "phase_reduce_costs";
    g.add(
        1700,
        plan,
        Wire(64),
        "phase_counts grouped claim range cost word masks point reads ordered fallback",
    )?;
    g.add(
        1701,
        host,
        Bridge(125, 0),
        "WTN snapshot claims phase_counts phases phase_runs indexed numeric ledger exact revision",
    )?;
    g.add(
        1702,
        cost,
        Contract,
        "phase_counts paired WTN original bridge index time RSS holdout forecast",
    )?;
    g.link("task_graph", Offers, plan)?;
    g.link("wtn", Offers, host)?;
    g.link(host, Requires, "host_authority")?;
    g.link(host, Requires, "exact_ledger")?;
    g.link(host, Uses, plan)?;
    g.link(plan, Uses, "phase_scan")?;
    g.link(plan, Requires, "pure_runtime")?;
    g.link(cost, Uses, "phase_pack_costs")?;
    g.link(cost, Uses, "phase_costs")?;
    for key in [plan, host] {
        g.link(key, MeasuredBy, cost)?;
        g.link(key, Requires, "bounded_context")?;
        g.link(key, Excludes, "implicit_write")?;
        g.link(key, Excludes, "retry_uncertain_write")?;
    }
    let files = [
        (1703, "src/book/phase/reduce.rs"),
        (1704, "src/book/phase/reduce/tests.rs"),
        (1705, "bridge/src/native/projection.rs"),
        (1706, "bridge/src/native/matched/phase/reduction.rs"),
        (1707, "proof/ledger/phase_reduce.smt2"),
        (1708, "source/src/native/duel/phase/reduce.rs"),
        (1709, "source/src/native/duel/phase/reduce/tests.rs"),
        (
            1710,
            "src/agent/context/calls/policy/tranche/phase/reduce.rs",
        ),
        (1711, "src/gatereview/input.rs"),
        (1712, "src/book/phase/reduce/ranges.rs"),
        (1713, "src/book/phase/reduce/ranges/tests.rs"),
        (1714, "proof/ledger/phase_ranges.smt2"),
        (1715, "source/src/native/duel/phase/ranges.rs"),
        (1716, "source/src/native/duel/phase/ranges/tests.rs"),
        (1717, "source/src/native/duel/phase/sparse/version.rs"),
    ];
    for (id, file) in files {
        g.add(
            id,
            file,
            Check,
            "phase reduction receipt word bounds exact WTN projection",
        )?;
    }
    for file in files.into_iter().map(|(_, s)| s).chain([
        "src/agent/context/calls/capabilities/query/show/history.rs",
        "src/agent/context/calls/policy/tranche/phase.rs",
        "src/book/phase.rs",
        "src/book/phase/render.rs",
        "src/book/post.rs",
        "bridge/protocol.json",
        "bridge/src/main.rs",
        "bridge/src/native/matched/phase.rs",
        "source/src/native.rs",
        "source/examples/zyme-meter.rs",
        "source/src/native/duel.rs",
        "source/src/native/duel/links.rs",
        "source/src/native/duel/phase.rs",
        "source/src/native/duel/phase/pack.rs",
        "source/src/native/duel/phase/fixture.rs",
        "source/src/native/duel/phase/lifecycle.rs",
        "source/src/native/duel/columns/samples.rs",
        "source/src/native/duel/columns/schema.rs",
        "source/src/plan/work/request.rs",
        "source/src/query/api.rs",
        "source/src/query/api/native.rs",
        "tests/capabilities/phase.rs",
    ]) {
        for key in [plan, host, cost] {
            g.link(key, CheckedBy, file)?;
        }
    }
    Ok(())
}
