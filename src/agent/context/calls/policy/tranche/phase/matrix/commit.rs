use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let [plan, prep, host, costs] = [
        "commit_matrix",
        "matrix_prepare",
        "wtn_commit_matrix",
        "event_matrix_costs",
    ];
    g.add(
        1870,
        plan,
        Wire(64),
        "append events atomic poststate phases windows matrix WTN post revision reuse read 135",
    )?;
    g.add(1871,prep,Wire(64),"prepare once quote 136 with exact read ticket before submit recover original cut lost response no retry")?;
    g.add(1872,host,Bridge(136,3),"WTN retained post revision approved write plus ordered phase matrix whole base same snapshot")?;
    g.add(
        1873,
        costs,
        Contract,
        "WTN add and phases MCP windows paired receipt file recovery elapsed RSS",
    )?;
    g.link("task_graph", Offers, plan)?;
    g.link("task_graph", Offers, prep)?;
    g.link("phase_matrix", Offers, plan)?;
    g.link(plan, Offers, prep)?;
    g.link(plan, Uses, "phase_matrix")?;
    g.link(plan, Uses, "lower_events")?;
    g.link(prep, Uses, plan)?;
    g.link(prep, Uses, "event_resume")?;
    g.link("wtn", Offers, host)?;
    g.link(host, Uses, plan)?;
    g.link(host, Offers, "wtn_event_recovery")?;
    g.link(host, Offers, "wtn_window_history")?;
    g.link("event_recovery", Uses, plan)?;
    g.link(costs, Uses, "phase_matrix_costs")?;
    g.link(costs, Uses, "event_program_costs")?;
    for key in ["host_authority", "verify_before_commit", "exact_ledger"] {
        g.link(host, Requires, key)?;
    }
    for key in [plan, prep] {
        g.link(key, Requires, "pure_runtime")?;
    }
    for key in [plan, prep, host] {
        g.link(key, MeasuredBy, costs)?;
        g.link(key, Requires, "bounded_context")?;
        g.link(key, Excludes, "implicit_write")?;
        g.link(key, Excludes, "retry_uncertain_write")?;
    }
    let paths = [
        (1874, "src/book/fused/matrix.rs"),
        (
            1875,
            "bridge/src/native/matched/phase/events/tests/matrix.rs",
        ),
        (1876, "proof/ledger/event_matrix.smt2"),
        (1877, "source/src/native/duel/phase/events/matrix.rs"),
        (1878, "source/src/native/duel/phase/events/matrix/trial.rs"),
        (
            1879,
            "src/agent/context/calls/policy/tranche/phase/matrix/commit.rs",
        ),
        (
            1880,
            "src/agent/context/calls/capabilities/query/show/history/matrix/commit.rs",
        ),
        (1881, "tests/capabilities/phase/matrix/commit.rs"),
    ];
    for (id, file) in paths {
        g.add(
            id,
            file,
            Check,
            "sealed matrix write same post revision and ticket before append",
        )?
    }
    for file in paths.map(|(_, f)| f).into_iter().chain([
        "src/book/phase/matrix.rs",
        "src/book/phase/matrix/evaluate.rs",
        "src/book/phase/matrix/schedule.rs",
        "proof/ledger/phase_matrix.smt2",
        "src/book/fused.rs",
        "src/book/fused/events.rs",
        "src/book/fused/recovery.rs",
        "src/book/fused/history.rs",
        "src/book/fused/history/resume.rs",
        "src/book/post.rs",
        "src/main.rs",
        "bridge/protocol.json",
        "bridge/src/main.rs",
        "bridge/src/native/matched/phase/events.rs",
        "bridge/src/native/matched/phase/events/tests.rs",
        "bridge/src/native/matched/phase/history.rs",
        "bridge/src/native/matched/phase/events/tests/windows.rs",
        "bridge/src/native/matched/phase/events/tests/resume.rs",
        "src/agent/context/calls/policy/tranche/phase/matrix.rs",
        "src/agent/context/calls/capabilities/query/show/history.rs",
        "src/agent/context/calls/capabilities/query/show/history/matrix.rs",
        "src/agent/context/calls/capabilities/query/show/streaming.rs",
        "tests/capabilities/phase/matrix.rs",
        "source/examples/zyme-meter.rs",
        "source/src/native.rs",
        "source/src/native/duel.rs",
        "source/src/native/duel/links.rs",
        "source/src/native/duel/phase/events.rs",
        "source/src/native/duel/phase/events/corpus.rs",
        "source/src/native/duel/phase/matrix.rs",
        "source/src/native/duel/phase/matrix/cases.rs",
        "source/src/native/duel/phase/matrix/wire.rs",
        "source/src/native/duel/columns/schema.rs",
        "source/src/native/duel/columns/samples.rs",
        "source/src/plan/work/request.rs",
        "source/src/query/api.rs",
        "source/src/query/api/native.rs",
    ]) {
        for key in [plan, prep, host, costs] {
            g.link(key, CheckedBy, file)?;
        }
    }
    Ok(())
}
