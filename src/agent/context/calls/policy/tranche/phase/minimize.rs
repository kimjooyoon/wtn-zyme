use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let (plan, costs, pipeline) = ("phase_minimize", "phase_minimize_costs", "phase_pipeline");
    g.add(1820,plan,Wire(64),"phase_counts shortest JSON ranges ordered repeated windows from verified compiler receipt minimum bytes")?;
    g.add(1821,costs,Contract,"expanded versus minimum ranges matched compiler request time live heap setup separate same WTN program")?;
    g.add(1822,pipeline,Wire(64),"task phase_read_min fresh revision or phase_quote_min poststate quote using previous selectors without replay")?;
    for key in [plan, pipeline] {
        g.link("task_graph", Offers, key)?;
        g.link("phase_program", Offers, key)?;
        g.link(key, Requires, "pure_runtime")?;
        g.link(key, Requires, "bounded_context")?;
    }
    g.link(plan, MeasuredBy, costs)?;
    g.link(pipeline, MeasuredBy, costs)?;
    g.link(plan, Offers, pipeline)?;
    for key in [plan, "phase_lowering", "commit_window_program"] {
        g.link(pipeline, Uses, key)?;
    }
    for k in [plan, costs, pipeline] {
        g.link(k, Excludes, "implicit_write")?;
        g.link(k, Excludes, "retry_uncertain_write")?;
    }
    for key in [
        "phase_program_costs",
        "phase_lowering_costs",
        "event_windows_costs",
        "event_program_costs",
    ] {
        g.link(costs, Uses, key)?;
    }
    let paths = [
        (1823, "src/book/phase/batch/compact.rs"),
        (1824, "src/book/phase/batch/compact/solver.rs"),
        (1825, "src/book/phase/batch/compact/tests.rs"),
        (1826, "proof/ledger/phase_minimize.smt2"),
        (1827, "source/src/native/duel/phase/sweep/minimize.rs"),
        (
            1828,
            "src/agent/context/calls/policy/tranche/phase/minimize.rs",
        ),
        (1829, "tests/capabilities/phase/minimize.rs"),
    ];
    for (id, file) in paths {
        g.add(
            id,
            file,
            Check,
            "phase_minimize optimal ordered ranges fresh quote and compiler parity",
        )?
    }
    for file in paths.map(|(_, file)| file).into_iter().chain([
        "src/agent/context/tasks.rs",
        "source/examples/zyme-heap/lowering.rs",
        "source/src/native/duel/phase/sweep/lowering.rs",
        "source/src/native/duel/phase/events/windows.rs",
        "tests/capabilities/phase/lowering.rs",
        "src/book/phase/batch.rs",
        "src/book/phase/batch/runs.rs",
        "src/book/phase/batch/runs/cursor.rs",
        "src/book/phase/batch/runs/directory.rs",
        "src/book/fused/windows.rs",
        "src/book/post.rs",
        "src/agent/context/calls/capabilities/query/show/history.rs",
        "src/agent/context/calls/policy/tranche/phase.rs",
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
        for key in [plan, costs, pipeline] {
            g.link(key, CheckedBy, file)?
        }
    }
    for key in [
        "phase_program",
        "commit_windows",
        "commit_window_program",
        "event_resume",
    ] {
        g.link(key, CheckedBy, paths[2].1)?;
        g.link(key, CheckedBy, paths[6].1)?;
    }
    Ok(())
}
