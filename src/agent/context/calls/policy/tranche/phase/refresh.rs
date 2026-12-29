use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let (plan, metrics, bind) = ("phase_refresh", "phase_refresh_costs", "phase_rebind");
    g.add(1910,plan,Wire(64),"phase_counts refresh previous checked read receipt change revision reply limit no edits exact canonical plan reuse")?;
    g.add(1911,metrics,Contract,"phase_refresh same verified compiler result direct repricing versus selected previous rebind ns and heap measured per request")?;
    g.link("task_graph", Offers, plan)?;
    g.link("phase_ingest", Offers, bind)?;
    g.link("phase_ingest", Offers, plan)?;
    g.link("phase_program", Offers, plan)?;
    g.link(plan, Offers, bind)?;
    for key in ["phase_program", "phase_batch", "phase_sweep"] {
        g.link(plan, Uses, key)?;
    }
    g.link(plan, MeasuredBy, metrics)?;
    g.link(bind, Uses, metrics)?;
    g.link(metrics, Uses, "phase_patch_costs")?;
    g.link(metrics, Uses, "phase_program_costs")?;
    g.link(plan, Requires, "pure_runtime")?;
    g.link(plan, Requires, "bounded_context")?;
    g.link(plan, Excludes, "implicit_write")?;
    g.link(plan, Excludes, "retry_uncertain_write")?;
    let inputs = [
        (1912, "src/book/phase/batch/compact/refresh.rs"),
        (1913, "src/book/phase/batch/compact/refresh/tests.rs"),
        (
            1914,
            "src/agent/context/calls/policy/tranche/phase/refresh.rs",
        ),
        (1915, "tests/capabilities/phase/refresh.rs"),
        (1916, "proof/ledger/phase_refresh.smt2"),
        (1917, "source/src/native/duel/phase/sweep/refresh.rs"),
        (1918, "source/src/native/duel/phase/sweep/refresh/tests.rs"),
    ];
    for (id, file) in inputs {
        g.add(
            id,
            file,
            Check,
            "phase_refresh exact prior receipt shared selector replay and scoped renewal",
        )?;
    }
    for (_, file) in inputs {
        g.link(bind, CheckedBy, file)?;
    }
    for file in inputs.map(|(_, p)| p).into_iter().chain([
        "src/book/phase.rs",
        "src/book/phase/batch.rs",
        "src/book/phase/batch/compact.rs",
        "src/book/phase/batch/compact/patch.rs",
        "src/book/phase/batch/evaluate.rs",
        "src/book/phase/batch/runs.rs",
        "src/book/phase/batch/runs/cursor.rs",
        "src/book/phase/batch/runs/cursor/lower.rs",
        "src/book/phase/batch/snapshot.rs",
        "src/agent/context/calls/policy/tranche/phase.rs",
        "src/agent/context/calls/capabilities/query/show/history.rs",
        "src/agent/context/calls/capabilities/query/show/history/ingest.rs",
        "src/agent/context/tasks.rs",
        "tests/capabilities/phase/batch.rs",
        "source/examples/zyme-heap/patch.rs",
        "source/examples/zyme-heap/lowering.rs",
        "source/src/native/duel/phase/sweep/patch.rs",
        "source/src/native/duel/phase/sweep/program.rs",
        "source/src/native/duel/phase/sweep.rs",
        "source/src/native/duel/phase.rs",
        "source/src/native/review.rs",
        "source/src/native/duel.rs",
        "source/src/native/duel/links.rs",
        "source/src/native/duel/columns/schema.rs",
        "source/src/native/duel/columns/samples.rs",
        "source/src/plan/work/request.rs",
        "source/src/query/api.rs",
        "source/src/query/api/native.rs",
        "source/src/gate.rs",
    ]) {
        for key in [plan, metrics] {
            g.link(key, CheckedBy, file)?;
        }
    }
    Ok(())
}
