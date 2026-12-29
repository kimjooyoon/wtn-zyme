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
        (768, 763),
        (769, 768),
        (770, 769),
        (770, 752),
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
        for s in steps.iter().filter(|s| s.name.starts_with("receipt_")) {
            g.link(s.key, CheckedBy, path)?;
        }
    }
    for (id, path) in [
        (771, "src/recovery/fence.rs"),
        (772, "tests/capabilities/fence.rs"),
        (773, "examples/evidence/reconnect/fence.rs"),
        (774, "proof/ledger/Fence.smt2"),
        (775, "ci/fence.sh"),
    ] {
        g.add(
            id,
            path,
            Check,
            "recovery interrupted read quarantine replay post payment",
        )?;
        for s in steps.iter().filter(|s| s.id >= 768) {
            g.link(s.key, CheckedBy, path)?;
        }
    }
    let key = "recover_batch";
    g.add(776,key,Wire(72),"coalesce reconnect reads compiled review receipts earnings pinned revision holds ordered batch no retry")?;
    for (id, file) in [
        (777, "src/recovery/flights.rs"),
        (778, "tests/capabilities/flights.rs"),
        (779, "proof/ledger/Flights.smt2"),
    ] {
        g.add(id, file, Check, "recovery coalescing scoped order")?;
        g.link(key, CheckedBy, file)?;
    }
    g.link("task_graph", Offers, key)?;
    for rule in ["host_authority", "bounded_context", "reconcile"] {
        g.link(key, Requires, rule)?;
    }
    for step in steps.iter().filter(|s| s.id <= 753) {
        g.link(key, Uses, step.key)?;
        if step.id != 750 {
            for file in [
                "src/recovery/flights.rs",
                "tests/capabilities/flights.rs",
                "proof/ledger/Flights.smt2",
            ] {
                g.link(step.key, CheckedBy, file)?;
            }
        }
    }
    for deny in ["implicit_write", "retry_uncertain_write"] {
        g.link(key, Excludes, deny)?;
    }
    let close = "reconcile_batch";
    g.add(1801, close, Wire(73), "recover reconcile verify pinned ordered receipt rows after interruption diagnostics replay conflict no retry")?;
    g.link("task_graph", Offers, close)?;
    for rule in [key, "host_authority", "bounded_context", "reconcile"] {
        g.link(close, Requires, rule)?;
    }
    for deny in ["implicit_write", "retry_uncertain_write"] {
        g.link(close, Excludes, deny)?;
    }
    for (id, path) in [
        (1802, "src/recovery/flights/close.rs"),
        (1803, "tests/capabilities/reconcile.rs"),
        (1804, "proof/ledger/Close.smt2"),
    ] {
        g.add(id, path, Check, "receipt replay same revision no retry")?;
        g.link(close, CheckedBy, path)?;
        for s in steps.iter().filter(|s| s.id >= 761) {
            g.link(s.key, CheckedBy, path)?;
        }
    }
    for s in steps.iter().filter(|s| s.id >= 761) {
        g.link(close, Uses, s.key)?;
    }
    let table = "review_table";
    g.add(1805,table,Wire(74),"compile approved buy or maker reviews scoped ticket dictionary duplicate approvals pinned receipt restart no retry")?;
    g.add(
        1810,
        "review_table_costs",
        Contract,
        "WTN approved ticket table measured reads input bytes elapsed peak rss",
    )?;
    g.link("task_graph", Offers, table)?;
    g.link(table, Uses, steps[0].key)?;
    g.link(steps[0].key, Alternative, table)?;
    g.link(table, MeasuredBy, "review_table_costs")?;
    for rule in ["host_authority", "bounded_context", "reconcile"] {
        g.link(table, Requires, rule)?;
    }
    for deny in ["implicit_write", "retry_uncertain_write"] {
        g.link(table, Excludes, deny)?;
    }
    for (id, path) in [
        (1806, "src/recovery/tickets.rs"),
        (1807, "tests/capabilities/tickets.rs"),
        (1808, "proof/ledger/Tickets.smt2"),
        (1809, "source/src/native/duel/review/tickets.rs"),
    ] {
        g.add(
            id,
            path,
            Check,
            "first approved owner exact ticket equality and bounded restoration",
        )?;
        for name in [table, steps[0].key, "review_table_costs"] {
            g.link(name, CheckedBy, path)?;
        }
    }
    let restore = "restore_reads";
    g.add(2020,restore,Wire(75),"restart recovery after lost reply restore saved ticket digest original approval positions read only no retry")?;
    g.add(
        2021,
        "restore_costs",
        Contract,
        "restore reads pinned WTN and grouped control paired time memory replay",
    )?;
    g.link("task_graph", Offers, restore)?;
    g.link(table, Offers, restore)?;
    g.link(key, Alternative, restore)?;
    g.link(restore, MeasuredBy, "restore_costs")?;
    for rule in [table, key, "host_authority", "bounded_context", "reconcile"] {
        g.link(restore, Requires, rule)?;
    }
    for deny in ["implicit_write", "retry_uncertain_write"] {
        g.link(restore, Excludes, deny)?;
    }
    for (i, file) in (2022..).zip([
        "src/recovery/flights/restore.rs",
        "tests/capabilities/restore.rs",
        "proof/ledger/Restore.smt2",
        "source/src/native/duel/review/flights/restore.rs",
    ]) {
        g.add(
            i,
            file,
            Check,
            "original approval index scoped restore first eligible ordered reads",
        )?;
        for name in [restore, "restore_costs"] {
            g.link(name, CheckedBy, file)?;
        }
    }
    for file in [
        "src/recovery/tickets.rs",
        "src/recovery/flights.rs",
        "proof/ledger/Tickets.smt2",
        "proof/ledger/Flights.smt2",
    ] {
        g.link(restore, CheckedBy, file)?;
    }
    Ok(())
}
