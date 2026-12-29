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
    let window = "preview_window";
    g.add(1611,window,Contract,"118 page local lifetime shared prefix fresh grants window retained vs restored memory heap latency")?;
    g.link(run, MeasuredBy, window)?;
    g.link(window, Uses, cost)?;
    g.link(window, Requires, "bounded_context")?;
    g.link(window, Requires, "pure_runtime")?;
    g.link(window, Excludes, "implicit_write")?;
    for (id, path) in [
        (
            1612,
            "src/agent/context/tasks/bundle/stream/columns/indexed/canonical.rs",
        ),
        (
            1613,
            "src/agent/context/tasks/bundle/stream/columns/indexed/decoder.rs",
        ),
        (
            1614,
            "src/agent/context/tasks/bundle/stream/columns/indexed/stage.rs",
        ),
        (1615, "proof/ledger/preview_window.smt2"),
        (1616, "source/src/native/duel/columns/group/window.rs"),
        (1617, "tests/capabilities/window.rs"),
        (1618, "src/findex/lookup.rs"),
        (1619, "src/findex/source.rs"),
        (1620, "src/resume/continuation.rs"),
    ] {
        g.add(
            id,
            path,
            Check,
            "window cross page replay references parser full prefix keys before release proof",
        )?;
        g.link(window, CheckedBy, path)?;
    }
    for (id, prefix) in crate::tranche::PREVIEW_PREFIX {
        let step = crate::tranche::FAMILIES
            .iter()
            .flat_map(|f| f.steps)
            .find(|s| s.id == id && s.fields.len() == usize::from(prefix) + 1)
            .ok_or((31, id as usize))?;
        g.link(window, Uses, step.key)?;
    }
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
        for op in [plan, run, cost, window] {
            g.link(op, CheckedBy, file)?;
        }
    }
    let rows = "preview_rows";
    g.add(2040, rows, Wire(76), "select preview rows by page range context budget window prefix cursor bytes after full check")?;
    let oracle = "preview_row_costs";
    g.add(
        2046,
        oracle,
        Contract,
        "preview rows oracle evidence reply bytes fixed host selection session",
    )?;
    g.link(rows, MeasuredBy, oracle)?;
    g.link(oracle, Uses, cost)?;
    for from in ["task_graph", "task_bundle", run, plan] {
        g.link(from, Offers, rows)?;
    }
    for target in ["bounded_context", "pure_runtime"] {
        g.link(rows, Requires, target)?;
    }
    for target in ["implicit_write", "retry_uncertain_write"] {
        g.link(rows, Excludes, target)?;
    }
    for target in ["task_bundle", "indexed_batch", run, cost] {
        g.link(rows, Uses, target)?;
    }
    for (i, file) in (2041..).zip([
        "src/preview.rs",
        "tests/capabilities/preview.rs",
        "proof/ledger/preview_rows.smt2",
        "source/src/native/duel/columns/group/projection.rs",
        "source/src/native/duel/columns/group/session.rs",
    ]) {
        g.add(
            i,
            file,
            Check,
            "exact bounded preview projection rows indexed replies refusal pinned oracle",
        )?;
        g.link(rows, CheckedBy, file)?;
        g.link(oracle, CheckedBy, file)?;
    }
    for file in [
        "src/agent.rs",
        "src/lib.rs",
        "src/agent/context/calls/capabilities/query/show/group.rs",
        "src/agent/context/tasks/bundle/stream/columns.rs",
        "source/src/native/duel/columns/group/compile.rs",
        "source/src/native/duel/columns/group/tests.rs",
        "source/src/native/duel/columns/group.rs",
        "source/src/native/duel/columns/schema.rs",
        "source/src/plan/work/request.rs",
        "source/src/query/api/native.rs",
    ] {
        g.link(rows, CheckedBy, file)?;
    }
    Ok(())
}
