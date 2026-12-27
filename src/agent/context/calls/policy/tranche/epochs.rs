use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let plan = "epoch_batch";
    let costs = "epoch_costs";
    g.add(
        1455,
        plan,
        Wire(64),
        "epoch snapshot batch read bank old visible roots pinned generations handles",
    )?;
    g.add(
        1456,
        costs,
        Contract,
        "reader isolation WTN snapshot scalar compiled cost calls tears publication",
    )?;
    g.link("task_graph", Offers, plan)?;
    g.link(plan, MeasuredBy, costs)?;
    for k in ["pure_runtime", "bounded_context", "host_authority"] {
        g.link(plan, Requires, k)?;
    }
    g.link(plan, Excludes, "implicit_write")?;
    for step in crate::isolate::STEPS {
        g.link(plan, Uses, step.key)?;
        g.link(step.key, MeasuredBy, costs)?;
    }
    for (i, file) in [
        "src/isolate/batch.rs",
        "src/isolate/readers.rs",
        "src/isolate/scan.rs",
        "tests/capabilities/epochs.rs",
        "source/src/native/duel/epochs.rs",
        "source/src/native/duel/epochs/fixture.rs",
        "source/src/native/duel/epochs/worker.rs",
        "source/src/native/duel/epochs/image.rs",
        "source/src/native/duel/epochs/tests.rs",
    ]
    .into_iter()
    .enumerate()
    {
        g.add(
            1457 + i as u16,
            file,
            Check,
            "reader snapshot bank paired scope oracle proof",
        )?;
        g.link(plan, CheckedBy, file)?;
        g.link(costs, CheckedBy, file)?;
    }
    for k in [plan, costs] {
        for file in [
            "src/isolate.rs",
            "tests/capabilities/isolate.rs",
            "proof/ledger/epochs.smt2",
        ] {
            g.link(k, CheckedBy, file)?;
        }
    }
    Ok(())
}
