use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let plan = "checked_plan";
    let costs = "resident_choice";
    g.add(
        1566,
        plan,
        Wire(64),
        "compile verify same step preview request reply budget exact output no implicit writes",
    )?;
    g.add(
        1567,
        costs,
        Contract,
        "optimize resident guarded selection time RSS heap retained evidence fallback",
    )?;
    g.link("task_graph", Offers, plan)?;
    g.link(plan, Uses, "indexed_plan")?;
    g.link(plan, Uses, "task_bundle")?;
    g.link(plan, MeasuredBy, costs)?;
    for rule in ["pure_runtime", "bounded_context"] {
        g.link(plan, Requires, rule)?;
    }
    g.link(plan, Excludes, "implicit_write")?;
    for r in ["resident_costs", "heap_costs", "pair_storage"] {
        g.link(costs, Uses, r)?;
    }
    for (id, file) in [
        (
            1568,
            "src/agent/context/tasks/bundle/stream/columns/checked.rs",
        ),
        (1569, "tests/capabilities/checked.rs"),
        (1570, "source/src/native/duel/columns/optimize.rs"),
        (1571, "source/src/native/duel/columns/optimize/compiler.rs"),
        (1572, "source/src/native/duel/columns/optimize/tests.rs"),
        (1573, "proof/ledger/optimize.smt2"),
        (1574, "source/src/native/duel/columns/samples.rs"),
    ] {
        g.add(id, file, Check, "bound workload compiler route validation")?;
        for k in [plan, costs] {
            g.link(k, CheckedBy, file)?;
        }
    }
    for file in [
        "src/book/post.rs",
        "source/src/native/duel/columns.rs",
        "source/src/native/duel/columns/schema.rs",
        "source/src/query/api.rs",
    ] {
        for k in [plan, costs] {
            g.link(k, CheckedBy, file)?;
        }
    }
    for (id, file) in [(1575, "tests/impact.rs"), (1576, "ci/impact.sh")] {
        g.add(id, file, Check, "impact receipt native replay validation")?;
    }
    for k in ["project_impact", "ordered_reuse"] {
        for file in ["src/main.rs", "tests/impact.rs", "ci/impact.sh"] {
            g.link(k, CheckedBy, file)?;
        }
    }
    Ok(())
}
