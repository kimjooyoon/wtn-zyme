use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let run = "replay_cover";
    let cost = "replay_cover_costs";
    g.add(2050,run,Wire(77),"compile exact minimum approved WTN replay_checks evidence conditions policies trusted snapshot read projection")?;
    g.add(2051,cost,Contract,"replay checks proof calls measured decisions condition cover held out ledger original paired resources")?;
    g.link("task_graph", Offers, run)?;
    g.link(run, MeasuredBy, cost)?;
    for step in crate::recheck::STEPS {
        g.link(step.key, Offers, run)?;
    }
    for key in ["host_authority", "bounded_context", "pure_runtime"] {
        g.link(run, Requires, key)?;
    }
    for key in ["implicit_write", "retry_uncertain_write"] {
        g.link(run, Excludes, key)?;
    }
    for (id, path) in (2052..).zip([
        "src/proof_cover.rs",
        "src/proof_cover/project.rs",
        "src/proof_cover/tests.rs",
        "proof/ledger/replay_cover.smt2",
        "tests/capabilities/cover.rs",
        "source/src/native/duel/cover.rs",
        "source/src/native/duel/cover/fixture.rs",
        "source/src/native/duel/cover/worker.rs",
        "src/agent/context/calls/policy/tranche/cover.rs",
    ]) {
        g.add(
            id,
            path,
            Check,
            "approved replay projection validation immutable context and raw response equality",
        )?;
        g.link(run, CheckedBy, path)?;
        g.link(cost, CheckedBy, path)?;
    }
    for file in [
        "src/agent.rs",
        "src/lib.rs",
        "src/agent/context/calls/capabilities/query/show/group.rs",
        "source/src/native/duel/rules.rs",
        "source/src/native/duel/columns/samples.rs",
        "source/src/plan/work/request.rs",
    ] {
        g.link(run, CheckedBy, file)?;
    }
    Ok(())
}
