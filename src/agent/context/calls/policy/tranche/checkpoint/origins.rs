use super::*;

pub(super) fn attach(g: &mut Graph, trace: &'static str, cost: &'static str) -> R<()> {
    let key = crate::origins::STEPS[0].key;
    g.link("wtn", Offers, key)?;
    g.link(trace, Offers, key)?;
    g.link(key, Uses, trace)?;
    g.link(key, MeasuredBy, cost)?;
    g.link(key, Excludes, "retry_uncertain_write")?;
    for (id, path) in [
        (2361, "tests/original/origins.rs"),
        (2362, "examples/blood/origins.rs"),
        (2364, "src/origins/rows.rs"),
        (
            2363,
            "src/agent/context/calls/policy/tranche/checkpoint/origins.rs",
        ),
    ] {
        g.add(
            id,
            path,
            Check,
            "all checkpoint origins filtered by partial observations through loss",
        )?;
        g.link(cost, CheckedBy, path)?;
        g.link(key, CheckedBy, path)?;
    }
    for path in [
        "src/floor/program.rs",
        "tests/original/trace.rs",
        "proof/floortrace/Program.lean",
        "examples/blood/selection.rs",
        "examples/blood/ordered.rs",
        "tests/original/floor_rule.rs",
        "source/src/relations/projection.rs",
        "source/src/change.rs",
        "source/tests/mcp_release.rs",
    ] {
        g.link(key, CheckedBy, path)?;
    }
    for path in [
        "src/origins.rs",
        "proof/floortrace/Origins.lean",
        "tests/capabilities/origins.rs",
    ] {
        g.link(cost, CheckedBy, path)?;
    }
    Ok(())
}
