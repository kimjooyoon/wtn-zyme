use super::*;
mod commit;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let (plan, host, costs) = ("phase_matrix", "wtn_phase_matrix", "phase_matrix_costs");
    g.add(1850,plan,Wire(64),"phases windows WTN MCP numbered ids stride repeat overlap columns compact phase_matrix_mcp")?;
    g.add(1851,host,Bridge(135,0),"WTN read matrix revision fixed claim scope base ordered first columns repeat strided windows")?;
    g.add(1852,costs,Contract,"WTN MCP phases vs matrix 135 payload parity full columns paired cold process time RSS prepared inputs")?;
    g.link("task_graph", Offers, plan)?;
    g.link("phase_program", Offers, plan)?;
    g.link("wtn", Offers, host)?;
    g.link(plan, Requires, "pure_runtime")?;
    g.link(host, Uses, plan)?;
    g.link(host, Requires, "exact_ledger")?;
    g.link(host, Requires, "host_authority")?;
    g.link(costs, Uses, "phase_program_costs")?;
    for key in [plan, host] {
        g.link(key, MeasuredBy, costs)?;
        g.link(key, Requires, "bounded_context")?;
    }
    for key in [plan, host, costs] {
        g.link(key, Excludes, "implicit_write")?;
        g.link(key, Excludes, "retry_uncertain_write")?;
    }
    let paths = [
        (1853, "proof/ledger/phase_matrix.smt2"),
        (1854, "src/book/phase/matrix.rs"),
        (1855, "src/book/phase/matrix/evaluate.rs"),
        (1856, "src/book/phase/matrix/schedule.rs"),
        (1857, "src/book/phase/matrix/tests.rs"),
        (
            1858,
            "src/agent/context/calls/policy/tranche/phase/matrix.rs",
        ),
        (
            1859,
            "src/agent/context/calls/capabilities/query/show/history/matrix.rs",
        ),
        (1860, "tests/capabilities/phase/matrix.rs"),
        (1861, "bridge/src/native/matched/phase/sweep/table.rs"),
        (1862, "source/src/native/duel/phase/matrix.rs"),
        (1863, "source/src/native/duel/phase/matrix/cases.rs"),
        (1864, "source/src/native/duel/phase/matrix/wire.rs"),
        (1865, "src/book/phase/matrix/tests/storage.rs"),
    ];
    for (id, file) in paths {
        g.add(
            id,
            file,
            Check,
            "phase_matrix ordinal projection prefix deltas grant whole base parity",
        )?;
    }
    for file in paths.map(|(_, f)| f).into_iter().chain([
        "src/book/phase.rs",
        "src/book/post.rs",
        "src/book/phase/reduce.rs",
        "src/agent/context/tasks.rs",
        "src/agent/context/calls/capabilities/query/show/history.rs",
        "src/agent/context/calls/policy/tranche/phase.rs",
        "bridge/protocol.json",
        "bridge/src/main.rs",
        "bridge/src/native/matched/phase/sweep.rs",
        "tests/capabilities/phase/minimize.rs",
        "source/examples/zyme-meter.rs",
        "source/src/native.rs",
        "source/src/native/duel.rs",
        "source/src/native/duel/links.rs",
        "source/src/native/duel/phase.rs",
        "source/src/native/duel/phase/sweep.rs",
        "source/src/native/duel/columns/schema.rs",
        "source/src/native/duel/columns/samples.rs",
        "source/src/plan/work/request.rs",
        "source/src/query/api.rs",
        "source/src/query/api/native.rs",
    ]) {
        for key in [plan, host, costs] {
            g.link(key, CheckedBy, file)?;
        }
    }
    commit::attach(g)
}
