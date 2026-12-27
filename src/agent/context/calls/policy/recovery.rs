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
        for (id, path, _) in files {
            if matches!(id, 754 | 756 | 758) || s.id <= 753 {
                g.link(s.key, CheckedBy, path)?;
            }
        }
    }
    for (src, dst) in [
        (751, 750),
        (752, 750),
        (753, 752),
        (761, 751),
        (762, 761),
        (763, 762),
    ] {
        let key = |id| steps.iter().find(|s| s.id == id).unwrap().key;
        g.link(key(src), Requires, key(dst))?;
    }
    for (id, path, tags) in [
        (764, "src/recovery/receipts.rs", "bound position and sum"),
        (
            765,
            "tests/capabilities/payouts.rs",
            "corrupt position and payout",
        ),
        (
            766,
            "proof/ledger/Payout.smt2",
            "split conservation and aggregate",
        ),
        (767, "ci/payout.sh", "payout projection parity"),
    ] {
        g.add(id, path, Check, tags)?;
        for s in &steps[4..] {
            g.link(s.key, CheckedBy, path)?;
        }
    }
    Ok(())
}
