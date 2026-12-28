use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let plan = "phase_batch";
    let host = "wtn_phase_batch";
    let costs = "phase_batch_costs";
    g.add(1740,plan,Wire(64),"phase_counts irregular multiple intervals repeated claims overlapping ranges auto select sweep union mixed widths")?;
    g.add(1741,host,Bridge(127,0),"WTN snapshot phase_counts arbitrary order prefix counts multiple variable width windows bounded same revision")?;
    g.add(
        1742,
        costs,
        Contract,
        "phase_batch paired WTN snapshot cold latency RSS compiler time input bytes range reuse",
    )?;
    g.link("task_graph", Offers, plan)?;
    g.link("wtn", Offers, host)?;
    g.link(host, Requires, "host_authority")?;
    g.link(host, Requires, "exact_ledger")?;
    g.link(host, Uses, plan)?;
    g.link(plan, Uses, "phase_sweep")?;
    g.link(plan, Requires, "pure_runtime")?;
    g.link(costs, Uses, "phase_sweep_costs")?;
    for key in [plan, host] {
        g.link(key, MeasuredBy, costs)?;
        g.link(key, Requires, "bounded_context")?;
        g.link(key, Excludes, "implicit_write")?;
        g.link(key, Excludes, "retry_uncertain_write")?;
    }
    let owned = [
        (1743, "src/book/phase/batch.rs"),
        (1744, "src/book/phase/batch/evaluate.rs"),
        (1745, "src/book/phase/batch/tests.rs"),
        (1746, "proof/ledger/phase_batch.smt2"),
        (1747, "source/src/native/duel/phase/sweep/batch.rs"),
        (
            1748,
            "src/agent/context/calls/policy/tranche/phase/batch.rs",
        ),
        (1749, "tests/capabilities/phase/batch.rs"),
    ];
    for (id, file) in owned {
        g.add(
            id,
            file,
            Check,
            "phase counts range set endpoint prefix sum cost oracle",
        )?;
    }
    for file in owned.map(|(_, path)| path).into_iter().chain([
        "src/book/phase/sweep.rs",
        "src/book/phase.rs",
        "src/book/post.rs",
        "src/book/phase/render.rs",
        "src/book/phase/reduce.rs",
        "bridge/protocol.json",
        "bridge/src/main.rs",
        "bridge/src/native/matched/phase.rs",
        "bridge/src/native/matched/phase/sweep.rs",
        "src/agent/context/calls/capabilities/query/show/history.rs",
        "src/agent/context/calls/policy/tranche/phase.rs",
        "tests/capabilities/phase.rs",
        "source/src/native.rs",
        "source/examples/zyme-meter.rs",
        "source/src/native/duel.rs",
        "source/src/native/duel/links.rs",
        "source/src/native/duel/phase.rs",
        "source/src/native/duel/phase/sweep.rs",
        "source/src/native/duel/phase/sweep/input.rs",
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
