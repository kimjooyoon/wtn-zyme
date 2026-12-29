use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let [plan, host, raw, costs] = [
        "phase_source",
        "wtn_phase_source",
        "wtn_phase_literal",
        "phase_source_costs",
    ];
    g.add(1920,plan,Wire(64),"WTN snapshot source compile phase_counts phases phase_runs sparse unordered IDs duplicate descending exact selector")?;
    g.add(
        1921,
        host,
        Bridge(140, 0),
        "pinned WTN snapshot source approved digest identical stdin read only",
    )?;
    g.add(
        1922,
        raw,
        Bridge(141, 0),
        "pinned literal ordered numeric claim sequence host approval reads and response cap",
    )?;
    g.add(
        1923,
        costs,
        Contract,
        "phase_source WTN snapshot same input bytes compile verify read render time peak memory",
    )?;
    g.link("task_graph", Offers, plan)?;
    g.link("phase_ingest", Offers, plan)?;
    g.link("phase_scan", Offers, plan)?;
    g.link(plan, Uses, "phase_pack")?;
    g.link(plan, Uses, "phase_scan")?;
    g.link(plan, Requires, "pure_runtime")?;
    for key in [host, raw] {
        g.link("wtn", Offers, key)?;
        g.link(key, Uses, plan)?;
        g.link(key, Requires, "host_authority")?;
        g.link(key, Requires, "exact_ledger")?;
    }
    for key in [plan, host, raw] {
        if key != raw {
            g.link(key, MeasuredBy, costs)?
        }
        g.link(key, Requires, "bounded_context")?;
        g.link(key, Excludes, "implicit_write")?;
        g.link(key, Excludes, "retry_uncertain_write")?;
    }
    let paths = [
        "src/book/phase/source.rs",
        "src/book/phase/source/tests.rs",
        "proof/ledger/phase_source.smt2",
        "bridge/src/native/matched/phase/sweep/selectors.rs",
        "src/agent/context/calls/policy/tranche/phase/source.rs",
        "source/src/native/duel/phase/source.rs",
        "source/src/native/duel/phase/source/tests.rs",
        "source/src/native/duel/columns/samples/source.rs",
        "tests/capabilities/phase/source.rs",
    ];
    for (id, file) in (1924..).zip(paths) {
        g.add(
            id,
            file,
            Check,
            "phase_source inversion sparse duplicates approvals and same WTN evidence",
        )?;
    }
    for file in paths.into_iter().chain([
        "src/book/phase.rs",
        "src/book/phase/pack.rs",
        "src/book/phase/pack/stream.rs",
        "src/book/phase/render.rs",
        "src/book/phase/reduce.rs",
        "src/main.rs",
        "src/agent/context/tasks.rs",
        "src/agent/context/calls/policy/tranche/phase.rs",
        "src/agent/context/calls/capabilities/query/show/history.rs",
        "src/agent/context/calls/capabilities/query/show/history/ingest.rs",
        "bridge/protocol.json",
        "bridge/src/main.rs",
        "bridge/src/native/matched/phase/sweep.rs",
        "source/examples/zyme-meter.rs",
        "source/src/native/duel.rs",
        "source/src/native/duel/links.rs",
        "source/src/native/duel/phase.rs",
        "source/src/native/duel/phase/fixture.rs",
        "source/src/native/duel/phase/pack.rs",
        "source/src/native/duel/phase/reduce.rs",
        "source/src/native/duel/columns/schema.rs",
        "source/src/native/duel/columns/samples.rs",
        "source/src/plan/work/request.rs",
        "source/src/query/api.rs",
        "source/src/query/api/native.rs",
        "tests/capabilities/phase.rs",
        "tests/capabilities/phase/batch.rs",
    ]) {
        for key in [plan, host, raw, costs] {
            g.link(key, CheckedBy, file)?;
        }
    }
    Ok(())
}
