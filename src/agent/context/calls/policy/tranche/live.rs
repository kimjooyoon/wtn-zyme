use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let key = "proof.live";
    g.add(
        2420,
        key,
        Tool,
        "witness capture live reward execution evidence catalog",
    )?;
    g.link("proof.blood", Offers, key)?;
    g.link(key, Uses, "proof.blood")?;
    g.link(key, Excludes, "implicit_write")?;
    for (id, path) in [
        (2421, "src/blood/live.rs"),
        (2422, "ci/blood/live.sh"),
        (2423, "examples/blood/live.rs"),
        (2424, "examples/blood/live/runner.rs"),
        (2425, "examples/blood/live/tests.rs"),
        (2426, "src/agent/context/calls/policy/tranche/live.rs"),
    ] {
        g.add(id, path, Check, "product witness runtime binding")?;
        g.link(key, CheckedBy, path)?;
    }
    for path in [
        "ci/blood/check.sh",
        "examples/blood/main.rs",
        "examples/blood/edits.rs",
        "src/blood/table.rs",
    ] {
        g.link(key, CheckedBy, path)?;
    }
    for (i, c) in crate::blood_live::CAPTURES.iter().enumerate() {
        let consumer = super::super::super::impact::is_consumer(c.runner);
        for (j, path) in [c.source, c.runner, c.script, c.spec, c.audit]
            .into_iter()
            .enumerate()
        {
            if consumer && path == c.runner {
                continue;
            }
            g.add(2430 + (5 * i + j) as u16, path, Check, c.scope)?;
            g.link(key, CheckedBy, path)?;
        }
        if !consumer {
            g.link(c.source, CheckedBy, c.runner)?;
            g.link(c.runner, CheckedBy, c.spec)?;
        }
        g.link(c.source, CheckedBy, c.spec)?;
        g.link(c.source, CheckedBy, c.script)?;
        if let Some(dep) = c.requires {
            g.link(
                c.source,
                CheckedBy,
                crate::blood_live::capture(dep).ok_or((36, i))?.source,
            )?;
        }
    }
    Ok(())
}
