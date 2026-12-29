use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let (plan, costs, rebind) = ("phase_patch", "phase_patch_costs", "phase_rebind");
    g.add(1830,plan,Wire(64),"phase_counts splice insert drop replace ordered ranges compact selector task phase_pair_patch read and quote")?;
    g.add(1831,costs,Contract,"phase_patch same target revision recompile from prior program versus minimum ranges matched time and heap rebind only")?;
    g.add(1832,rebind,Tool,"work phase_rebind verified train holdout route scoped phase_read_patch or phase_read_min new revision")?;
    for key in [plan, rebind] {
        g.link("task_graph", Offers, key)?;
        g.link("phase_program", Offers, key)?;
        g.link(key, Requires, "pure_runtime")?;
        g.link(key, Requires, "bounded_context")?;
    }
    g.link(plan, MeasuredBy, costs)?;
    g.link(rebind, Uses, costs)?;
    g.link(plan, Offers, rebind)?;
    g.link(rebind, Uses, "phase_pipeline")?;
    g.link(rebind, Uses, "source_graph")?;
    for key in [
        "phase_lowering",
        "commit_window_program",
        "event_resume",
        "phase_minimize",
    ] {
        g.link(plan, Uses, key)?;
    }
    for key in [plan, costs, rebind] {
        g.link(key, Excludes, "implicit_write")?;
        g.link(key, Excludes, "retry_uncertain_write")?;
    }
    for key in [
        "phase_minimize_costs",
        "phase_program_costs",
        "event_program_costs",
    ] {
        g.link(costs, Uses, key)?;
    }
    let paths = [
        (1833, "proof/ledger/phase_patch.smt2"),
        (1834, "src/book/phase/batch/compact/patch.rs"),
        (1835, "src/book/phase/batch/compact/patch/tests.rs"),
        (
            1836,
            "src/agent/context/calls/policy/tranche/phase/patch.rs",
        ),
        (1837, "tests/capabilities/phase/patch.rs"),
        (1838, "source/examples/zyme-heap/patch.rs"),
        (1839, "source/src/native/duel/phase/sweep/patch.rs"),
        (1840, "source/src/native/duel/phase/sweep/patch/tests.rs"),
        (1841, "source/src/gate.rs"),
        (1842, "source/src/native/review.rs"),
    ];
    for (id, file) in paths {
        g.add(
            id,
            file,
            Check,
            "phase_patch ordered splice fresh rebind read quote history parity",
        )?
    }
    for file in paths.map(|(_, file)| file).into_iter().chain([
        "source/src/main.rs",
        "source/src/native/duel/columns/optimize.rs",
        "src/book/phase/batch/compact.rs",
        "src/book/phase/batch/compact/solver.rs",
        "src/book/phase/batch/compact/tests.rs",
        "src/book/phase/batch/runs/cursor/lower.rs",
        "src/book/fused/history.rs",
        "src/book/fused/history/resume.rs",
        "src/book/fused/events.rs",
        "tests/capabilities/phase/minimize.rs",
        "source/src/native/duel/phase/sweep/minimize.rs",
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
        for key in [plan, costs, rebind] {
            g.link(key, CheckedBy, file)?
        }
    }
    for key in [
        "phase_program",
        "phase_lowering",
        "phase_minimize",
        "commit_window_program",
        "event_resume",
    ] {
        g.link(key, CheckedBy, paths[2].1)?;
        g.link(key, CheckedBy, paths[4].1)?;
    }
    Ok(())
}
