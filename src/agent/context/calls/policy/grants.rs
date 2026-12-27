use super::*;
use crate::grants::STEPS;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let checks = [
        (
            790,
            "src/grants.rs",
            "pinned read witness and reply visibility",
        ),
        (
            791,
            "src/grants/wire.rs",
            "pure grant snapshot task projections",
        ),
        (
            792,
            "tests/capabilities/grants.rs",
            "scope session generation alias refusal",
        ),
        (
            793,
            "proof/ledger/Visibility.smt2",
            "visibility conjunction and effect ceiling",
        ),
        (
            794,
            "examples/evidence/reconnect/visibility.rs",
            "original WTN named input revocation",
        ),
        (795, "ci/visibility.sh", "visibility replay proof"),
    ];
    for (id, path, tags) in checks {
        g.add(id, path, Check, tags)?;
    }
    for s in STEPS {
        g.add(s.id, s.key, Wire(63), s.tags)?;
        g.link("task_graph", Offers, s.key)?;
        for rule in ["host_authority", "pure_runtime", "bounded_context"] {
            g.link(s.key, Requires, rule)?;
        }
        g.link(s.key, Excludes, "implicit_write")?;
        if let Some(prev) = s.after {
            g.link(
                s.key,
                Requires,
                STEPS.iter().find(|p| p.id == prev).ok_or((31, 0))?.key,
            )?;
        }
        for (_, file, _) in checks {
            g.link(s.key, CheckedBy, file)?;
        }
    }
    Ok(())
}
