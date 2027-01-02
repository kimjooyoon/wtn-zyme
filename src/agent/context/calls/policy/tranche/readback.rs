use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let program = crate::readback::STEPS[0].key;
    let log = crate::readback::STEPS[1].key;
    let cost = "reward.receipt_cost";
    g.add(
        2402,
        cost,
        Contract,
        "WTN revision bound history scan guarded memo indexed status lost acknowledgement p95 heap",
    )?;
    for key in [log, program] {
        g.link("wtn", Offers, key)?;
        g.link(key, Excludes, "retry_uncertain_write")?;
    }
    g.link(log, Uses, program)?;
    g.link(log, Uses, "reward.review_revision")?;
    g.link(log, MeasuredBy, cost)?;
    g.link(program, Offers, log)?;
    for (id, path) in [
        (2403, "src/readback/log.rs"),
        (2404, "tests/original/notes.rs"),
        (2405, "tests/original/review.rs"),
        (2406, "tests/original/readback.rs"),
        (2407, "examples/blood/receipts.rs"),
        (2408, "src/agent/context/calls/policy/tranche/readback.rs"),
    ] {
        g.add(
            id,
            path,
            Check,
            "WTN single award annotation simulation and indexed readback",
        )?;
        g.link(log, CheckedBy, path)?;
        g.link(cost, CheckedBy, path)?;
    }
    for path in [
        "tests/original/review_rule.rs",
        "src/kernel/projector.rs",
        "ci/blood/check.sh",
        "ci/blood/tools.sh",
        "examples/blood/ordered.rs",
        "examples/blood/main.rs",
        "examples/blood/selection.rs",
        "perf/src/meter.rs",
        "source/src/relations/projection.rs",
        "source/src/change.rs",
        "source/tests/mcp_release.rs",
        "src/tranche.rs",
    ] {
        g.link(log, CheckedBy, path)?;
    }
    for path in [
        "src/readback.rs",
        "tests/capabilities/readback.rs",
        "proof/readback/Status.lean",
    ] {
        g.link(cost, CheckedBy, path)?;
    }
    Ok(())
}
