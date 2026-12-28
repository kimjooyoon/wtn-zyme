use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let plan = "phase_sweep";
    let host = "wtn_phase_sweep";
    let cost = "phase_sweep_costs";
    g.add(1720,plan,Wire(64),"sliding phase_counts rolling overlapping window series positive negative stride bounded count reduction")?;
    g.add(1721,host,Bridge(126,0),"WTN snapshot phase_counts ordered windows fixed width sealed exact ledger claims positions cap")?;
    g.add(
        1722,
        cost,
        Contract,
        "phase_sweep paired cold WTN snapshot time RSS input bytes compile holdout cost",
    )?;
    g.link("task_graph", Offers, plan)?;
    g.link("wtn", Offers, host)?;
    g.link(host, Requires, "host_authority")?;
    g.link(host, Requires, "exact_ledger")?;
    g.link(host, Uses, plan)?;
    g.link(plan, Uses, "phase_reduce")?;
    g.link(plan, Requires, "pure_runtime")?;
    g.link(cost, Uses, "phase_reduce_costs")?;
    for key in [plan, host] {
        g.link(key, MeasuredBy, cost)?;
        g.link(key, Requires, "bounded_context")?;
        g.link(key, Excludes, "implicit_write")?;
        g.link(key, Excludes, "retry_uncertain_write")?;
    }
    let files = [
        (1723, "src/book/phase/sweep.rs"),
        (1724, "src/book/phase/sweep/tests.rs"),
        (1725, "bridge/src/native/matched/phase/sweep.rs"),
        (1726, "proof/ledger/phase_sweep.smt2"),
        (1727, "source/src/native/duel/phase/sweep.rs"),
        (1728, "source/src/native/duel/phase/sweep/input.rs"),
        (1729, "source/src/native/duel/phase/sweep/tests.rs"),
        (1730, "source/src/native/duel/launch.rs"),
        (
            1731,
            "src/agent/context/calls/policy/tranche/phase/sweep.rs",
        ),
        (1732, "src/book/phase/sweep/window.rs"),
        (1733, "proof/ledger/phase_window.smt2"),
    ];
    for (id, file) in files {
        g.add(
            id,
            file,
            Check,
            "phase counts sliding bounds proof revision WTN comparison",
        )?;
    }
    for file in files.into_iter().map(|(_, s)| s).chain([
        "src/agent/context/calls/capabilities/query/show/history.rs",
        "src/agent/context/calls/policy/tranche/phase.rs",
        "src/book/phase.rs",
        "src/book/phase/reduce.rs",
        "src/book/phase/render.rs",
        "src/book/post.rs",
        "bridge/protocol.json",
        "bridge/src/main.rs",
        "bridge/src/native/matched/phase.rs",
        "source/src/native.rs",
        "source/examples/zyme-meter.rs",
        "source/src/native/duel.rs",
        "source/src/native/duel/links.rs",
        "source/src/native/duel/phase.rs",
        "source/src/native/duel/phase/reduce.rs",
        "source/src/native/duel/phase/lifecycle.rs",
        "source/src/native/duel/columns/samples.rs",
        "source/src/native/duel/columns/schema.rs",
        "source/src/plan/work/request.rs",
        "source/src/query/api.rs",
        "source/src/query/api/native.rs",
        "tests/capabilities/phase.rs",
    ]) {
        for key in [plan, host, cost] {
            g.link(key, CheckedBy, file)?;
        }
    }
    Ok(())
}
