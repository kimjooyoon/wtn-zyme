use super::*;
pub(super) fn attach(g: &mut Graph) -> R<()> {
    let [plan, host, costs] = ["phase_ingest", "wtn_phase_ingest", "phase_ingest_costs"];
    g.add(1890,plan,Wire(64),"WTN snapshot phase_counts LF source stream infer contiguous IDs compile verify ordered ranges ingest minimize")?;
    g.add(
        1891,
        host,
        Bridge(138, 0),
        "WTN phase_counts identical stdin approved digest pinned revision read only exact bytes",
    )?;
    g.add(1892,costs,Contract,"WTN snapshot original request input parse lower and execute elapsed peak RSS paired against 138")?;
    g.link("task_graph", Offers, plan)?;
    g.link("phase_program", Offers, plan)?;
    g.link("wtn", Offers, host)?;
    for prev in ["phase_program", "phase_batch", "phase_sweep"] {
        g.link(plan, Uses, prev)?;
    }
    g.link(plan, Offers, "phase_minimize")?;
    g.link(plan, Offers, "phase_patch")?;
    g.link(plan, Requires, "pure_runtime")?;
    g.link(host, Uses, plan)?;
    g.link(host, Requires, "host_authority")?;
    g.link(host, Requires, "exact_ledger")?;
    g.link(costs, Uses, "phase_program_costs")?;
    for key in [plan, host] {
        g.link(key, MeasuredBy, costs)?;
        g.link(key, Requires, "bounded_context")?;
        g.link(key, Excludes, "implicit_write")?;
        g.link(key, Excludes, "retry_uncertain_write")?;
    }
    let inputs = [
        (1893, "src/book/phase/batch/snapshot.rs"),
        (1894, "src/book/phase/batch/snapshot/scan.rs"),
        (1895, "src/book/phase/batch/snapshot/tests.rs"),
        (1896, "bridge/src/native/matched/phase/sweep/snapshot.rs"),
        (1897, "source/src/native/duel/phase/sweep/ingest.rs"),
        (1898, "proof/ledger/phase_ingest.smt2"),
        (
            1899,
            "src/agent/context/calls/policy/tranche/phase/ingest.rs",
        ),
        (
            1900,
            "src/agent/context/calls/capabilities/query/show/history/ingest.rs",
        ),
        (1901, "tests/capabilities/phase/ingest.rs"),
    ];
    for (id, file) in inputs {
        g.add(
            id,
            file,
            Check,
            "phase_ingest canonical snapshot stream exact compiled inverse",
        )?;
    }
    for file in inputs.map(|(_, path)| path).into_iter().chain([
        "src/book/phase/batch.rs",
        "src/book/phase/batch/evaluate.rs",
        "src/book/post.rs",
        "src/agent/context/calls/capabilities/query/show/history.rs",
        "src/agent/context/calls/policy/tranche/phase.rs",
        "bridge/protocol.json",
        "bridge/src/main.rs",
        "bridge/src/native/matched/phase/sweep.rs",
        "source/examples/zyme-meter.rs",
        "source/src/native.rs",
        "source/src/native/duel.rs",
        "source/src/native/duel/links.rs",
        "source/src/native/duel/phase.rs",
        "source/src/native/duel/phase/sweep.rs",
        "source/src/native/duel/phase/sweep/batch.rs",
        "source/src/native/duel/columns/schema.rs",
        "source/src/native/duel/columns/samples.rs",
        "source/src/plan/work/request.rs",
        "source/src/query/api.rs",
        "source/src/query/api/native.rs",
        "tests/capabilities/phase.rs",
        "src/book/phase.rs",
        "src/book/phase/batch/runs.rs",
        "src/book/phase/batch/compact.rs",
        "source/src/native/duel/phase/sweep/program.rs",
        "src/main.rs",
        "tests/capabilities/phase/batch.rs",
    ]) {
        for key in [plan, host, costs] {
            g.link(key, CheckedBy, file)?;
        }
    }
    Ok(())
}
