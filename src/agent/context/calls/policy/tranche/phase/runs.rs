use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let plan = "phase_program";
    let host = "wtn_phase_program";
    let costs = "phase_program_costs";
    let cursor = "phase_cursor";
    g.add(
        1780,
        cursor,
        Contract,
        "bounded fixed array merge sorted endpoints vs heap bytes allocation program snapshot 130",
    )?;
    g.add(1770,plan,Wire(64),"phase_counts mixed windows ordered repeats strides compact bytecode choose smaller program exact ranges")?;
    g.add(
        1771,
        host,
        Bridge(130, 0),
        "WTN phase_counts run decoder bounded reads on one snapshot exact revision and scope",
    )?;
    g.add(
        1772,
        costs,
        Contract,
        "WTN snapshot vs program paired time RSS compiler ns wire bytes same batch oracle",
    )?;
    g.link("task_graph", Offers, plan)?;
    g.link("phase_batch", Offers, plan)?;
    g.link("wtn", Offers, host)?;
    g.link(plan, Uses, "phase_batch")?;
    g.link(plan, Requires, "pure_runtime")?;
    g.link(host, Uses, plan)?;
    g.link(host, Requires, "host_authority")?;
    g.link(host, Requires, "exact_ledger")?;
    g.link(costs, Uses, "phase_batch_costs")?;
    g.link(cursor, Uses, costs)?;
    g.link(host, MeasuredBy, cursor)?;
    g.link("event_resume", Uses, cursor)?;
    g.link(cursor, Excludes, "implicit_write")?;
    g.link(cursor, Excludes, "retry_uncertain_write")?;
    g.link("event_resume", Uses, plan)?;
    for key in [plan, host] {
        g.link(key, Requires, "bounded_context")?;
        g.link(key, Excludes, "implicit_write")?;
        g.link(key, Excludes, "retry_uncertain_write")?;
        g.link(key, MeasuredBy, costs)?;
    }
    let inputs = [
        (1773, "src/book/phase/batch/runs.rs"),
        (1774, "src/book/phase/batch/runs/tests.rs"),
        (1775, "proof/ledger/phase_program.smt2"),
        (1776, "src/agent/context/calls/policy/tranche/phase/runs.rs"),
        (1777, "source/src/native/duel/phase/sweep/program.rs"),
        (1778, "tests/capabilities/phase/program.rs"),
        (1779, "bridge/src/native/matched/phase/sweep/program.rs"),
        (1781, "src/book/phase/batch/runs/cursor.rs"),
        (1782, "source/src/native/duel/phase/sweep/cursor.rs"),
        (1783, "source/examples/zyme-heap/cursor.rs"),
        (1784, "proof/ledger/phase_cursor.smt2"),
    ];
    for (id, path) in inputs {
        g.add(
            id,
            path,
            Check,
            "phase_program canonical widths delta order expansion repeated output grant",
        )?;
    }
    for file in inputs.map(|(_, path)| path).into_iter().chain([
        "src/book/phase/batch.rs",
        "src/book/phase/batch/evaluate.rs",
        "src/book/fused/history/resume.rs",
        "src/book/post.rs",
        "src/agent/context/calls/capabilities/query/show/history.rs",
        "src/agent/context/calls/policy/tranche/phase.rs",
        "bridge/protocol.json",
        "bridge/src/main.rs",
        "bridge/src/native/matched/phase/sweep.rs",
        "bridge/src/native/matched/phase/events/tests/resume.rs",
        "source/examples/zyme-meter.rs",
        "source/examples/zyme-heap.rs",
        "perf/src/meter.rs",
        "src/book/fused/history.rs",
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
        "tests/capabilities/event_resume.rs",
    ]) {
        for key in [plan, host, costs, cursor] {
            g.link(key, CheckedBy, file)?;
        }
    }
    Ok(())
}
