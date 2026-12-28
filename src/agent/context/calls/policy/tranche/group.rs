use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let plan = "preview_group_plan";
    let run = "preview_group";
    let cost = "preview_group_costs";
    g.add(
        1601,
        plan,
        Wire(64),
        "compile heterogeneous preview group pages sequence exact oracle wire shared arguments 119",
    )?;
    g.add(
        1602,
        run,
        Wire(64),
        "batch different steps one request ordered results shared slots last use 118",
    )?;
    g.add(
        1603,
        cost,
        Contract,
        "preview group versus separate verified route paired elapsed memory peak calls",
    )?;
    for op in [plan, run] {
        g.link("task_graph", Offers, op)?;
        g.link(op, Requires, "bounded_context")?;
        g.link(op, Requires, "pure_runtime")?;
        g.link(op, Excludes, "implicit_write")?;
        g.link(op, MeasuredBy, cost)?;
    }
    g.link(plan, Uses, run)?;
    g.link(plan, Uses, "task_bundle")?;
    g.link(run, Uses, "indexed_batch")?;
    g.link(cost, Uses, "resident_choice")?;
    let checks = [
        (
            1604,
            "src/agent/context/tasks/bundle/stream/columns/indexed/group.rs",
        ),
        (1605, "tests/capabilities/group.rs"),
        (1606, "source/src/native/duel/columns/group.rs"),
        (1607, "source/src/native/duel/columns/group/compile.rs"),
        (1608, "source/src/native/duel/columns/group/tests.rs"),
        (1609, "proof/ledger/preview_group.smt2"),
        (
            1610,
            "src/agent/context/calls/capabilities/query/show/group.rs",
        ),
    ];
    for (id, path) in checks {
        g.add(
            id,
            path,
            Check,
            "preview group isolation equivalence proof scope admission",
        )?;
    }
    for file in checks.into_iter().map(|(_, file)| file).chain([
        "src/book/post.rs",
        "src/agent/context/tasks/bundle/stream.rs",
        "src/agent/context/tasks/bundle/stream/columns.rs",
        "src/agent/context/tasks/bundle/stream/columns/indexed.rs",
        "source/src/native/duel/columns.rs",
        "source/src/native/duel/columns/samples.rs",
        "source/src/native/duel/columns/schema.rs",
        "source/examples/zyme-meter.rs",
        "source/examples/zyme-heap.rs",
    ]) {
        for op in [plan, run, cost] {
            g.link(op, CheckedBy, file)?;
        }
    }
    Ok(())
}
