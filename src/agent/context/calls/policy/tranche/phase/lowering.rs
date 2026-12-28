use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let plan = "phase_lowering";
    let costs = "phase_lowering_costs";
    g.add(1811,plan,Wire(64),"phase_counts compile ranges without expansion bounded array endpoint union fixed tile identical grant seal")?;
    g.add(1812,costs,Contract,"compiler request time and requested live heap 130 vs 132 same phase_program and WTN observation")?;
    g.link("task_graph", Offers, plan)?;
    g.link("phase_program", Offers, plan)?;
    g.link(plan, Alternative, "phase_program")?;
    g.link(plan, Requires, "pure_runtime")?;
    g.link(plan, Requires, "bounded_context")?;
    g.link(plan, MeasuredBy, costs)?;
    g.link(costs, Uses, "phase_program_costs")?;
    for k in [plan, costs] {
        g.link(k, Excludes, "implicit_write")?;
        g.link(k, Excludes, "retry_uncertain_write")?;
    }
    let paths = [
        (1813, "src/book/phase/batch/runs/cursor/lower.rs"),
        (1814, "src/book/phase/batch/runs/cursor/lower/tests.rs"),
        (1815, "proof/ledger/phase_lowering.smt2"),
        (1816, "source/examples/zyme-heap/lowering.rs"),
        (1817, "source/src/native/duel/phase/sweep/lowering.rs"),
        (
            1818,
            "src/agent/context/calls/policy/tranche/phase/lowering.rs",
        ),
        (1819, "tests/capabilities/phase/lowering.rs"),
    ];
    for (id, file) in paths {
        g.add(
            id,
            file,
            Check,
            "phase_lowering coverage segments delivery identity requested heap",
        )?;
    }
    for file in paths.map(|(_, file)| file).into_iter().chain([
        "src/book/phase/batch.rs",
        "src/book/phase/batch/runs.rs",
        "src/book/phase/batch/runs/cursor.rs",
        "src/book/phase/batch/runs/directory.rs",
        "src/book/fused/windows.rs",
        "src/book/post.rs",
        "src/agent/context/calls/capabilities/query/show/history.rs",
        "src/agent/context/calls/policy/tranche/phase.rs",
        "tests/capabilities/phase.rs",
        "source/examples/zyme-heap.rs",
        "perf/src/meter.rs",
        "source/src/native.rs",
        "source/src/native/duel.rs",
        "source/src/native/duel/links.rs",
        "source/src/native/duel/phase.rs",
        "source/src/native/duel/phase/sweep.rs",
        "source/src/native/duel/phase/sweep/batch.rs",
        "source/src/native/duel/phase/sweep/program.rs",
        "source/src/native/duel/columns/schema.rs",
        "source/src/native/duel/columns/samples.rs",
        "source/src/plan/work/request.rs",
        "source/src/query/api.rs",
        "source/src/query/api/native.rs",
    ]) {
        for key in [plan, costs] {
            g.link(key, CheckedBy, file)?;
        }
    }
    for key in ["commit_window_program", "event_resume", "event_recovery"] {
        g.link(key, CheckedBy, paths[0].1)?;
        g.link(key, CheckedBy, paths[1].1)?;
    }
    Ok(())
}
