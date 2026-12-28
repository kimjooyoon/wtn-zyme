use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let stream = "phase_wire";
    let reuse = "phase_reuse";
    let cost = "phase_compile_costs";
    g.add(
        1690,
        stream,
        Wire(64),
        "stream ordered claim IDs JSON without value tree bounded runs phase scan",
    )?;
    g.add(1691,reuse,Wire(64),"recover reusable selector residual ordered claim ranges exact prior frame digest fresh revision")?;
    g.add(
        1692,
        cost,
        Contract,
        "phase wire release compile elapsed peak heap costs setup break even reuse",
    )?;
    for key in [stream, reuse] {
        g.link("task_graph", Offers, key)?;
        g.link(key, Requires, "pure_runtime")?;
        g.link(key, Requires, "bounded_context")?;
        g.link(key, Excludes, "implicit_write")?;
        g.link(key, Excludes, "retry_uncertain_write")?;
        g.link(key, MeasuredBy, cost)?;
    }
    g.link(stream, Uses, "phase_pack")?;
    g.link(reuse, Uses, "phase_scan")?;
    g.link("phase_pack", MeasuredBy, cost)?;
    g.link(cost, Uses, "phase_pack_costs")?;
    for (id, file) in [
        (1693, "src/book/phase/pack/stream.rs"),
        (1694, "src/book/phase/pack/wire_tests.rs"),
        (1695, "src/book/phase/residual.rs"),
        (1696, "proof/ledger/phase_wire.smt2"),
        (1697, "source/src/native/duel/phase/wire.rs"),
        (1698, "source/examples/zyme-heap/wire.rs"),
        (1699, "src/agent/context/calls/policy/tranche/phase/wire.rs"),
    ] {
        g.add(
            id,
            file,
            Check,
            "ordered selector release heap and setup parity",
        )?;
        for key in [stream, reuse, cost] {
            g.link(key, CheckedBy, file)?;
        }
    }
    for file in [
        "src/agent.rs",
        "src/book/post.rs",
        "src/book/phase.rs",
        "src/book/phase/pack.rs",
        "src/book/phase/render.rs",
        "src/agent/context/calls/capabilities/query/show/history.rs",
        "src/agent/context/calls/policy/tranche/phase.rs",
        "source/examples/zyme-heap.rs",
        "perf/src/meter.rs",
        "source/src/native.rs",
        "source/src/native/duel.rs",
        "source/src/native/duel/links.rs",
        "source/src/native/duel/phase.rs",
        "source/src/native/duel/phase/pack.rs",
        "source/src/native/duel/columns/samples.rs",
        "source/src/native/duel/columns/schema.rs",
        "source/src/plan/work/request.rs",
        "source/src/query/api.rs",
        "source/src/query/api/native.rs",
    ] {
        for key in [stream, reuse, cost] {
            g.link(key, CheckedBy, file)?;
        }
    }
    Ok(())
}
