use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let files = [
        (759, "ci/reconnect.sh", "replay decision table binding"),
        (
            760,
            "examples/evidence/reconnect/decisions.rs",
            "adversarial wire checks",
        ),
        (754, "src/recovery.rs", "review scope read compiler"),
        (
            755,
            "tests/capabilities/reconnect.rs",
            "lost reply mutations replay",
        ),
        (
            756,
            "examples/evidence/reconnect.rs",
            "WTN receipts earnings original request parity",
        ),
        (757, "proof/ledger/Recovery.smt2", "read selection no retry"),
        (
            758,
            "src/recovery/schema.rs",
            "review task graph signatures",
        ),
    ];
    for (id, path, tags) in files {
        g.add(id, path, Check, tags)?;
    }
    let steps = crate::recovery::STEPS;
    for s in steps {
        g.add(s.id, s.key, Wire(63), s.tags)?;
        g.link("task_graph", Offers, s.key)?;
        for rule in ["host_authority", "reconcile", "bounded_context"] {
            g.link(s.key, Requires, rule)?;
        }
        for deny in ["implicit_write", "retry_uncertain_write"] {
            g.link(s.key, Excludes, deny)?;
        }
        for (_, path, _) in files {
            g.link(s.key, CheckedBy, path)?;
        }
    }
    for pair in steps.windows(2) {
        g.link(pair[1].key, Requires, pair[0].key)?;
    }
    Ok(())
}
