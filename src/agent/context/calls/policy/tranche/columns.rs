use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let batch = "column_batch";
    let plan = "column_plan";
    let costs = "column_costs";
    g.add(
        1466,
        batch,
        Wire(64),
        "column fixed shared fields same step pure ordered preview",
    )?;
    g.add(
        1467,
        plan,
        Wire(64),
        "compile shortest wire pack repeated tasks input budget",
    )?;
    g.add(
        1468,
        costs,
        Contract,
        "paired preview request bytes time memory WTN replay",
    )?;
    for k in [batch, plan] {
        g.link("task_graph", Offers, k)?;
        g.link(k, Requires, "bounded_context")?;
        g.link(k, Requires, "pure_runtime")?;
        g.link(k, Excludes, "implicit_write")?;
        g.link(k, MeasuredBy, costs)?;
    }
    g.link(plan, Uses, batch)?;
    g.link(plan, Uses, "task_bundle")?;
    for (i, file) in [
        "src/agent/context/tasks/bundle/stream/columns.rs",
        "tests/capabilities/columns.rs",
        "proof/ledger/columns.smt2",
        "source/src/native/duel/columns.rs",
        "source/src/native/duel/columns/program.rs",
    ]
    .into_iter()
    .enumerate()
    {
        g.add(
            1469 + i as u16,
            file,
            Check,
            "shared column compilation replay equivalence",
        )?;
        for k in [batch, plan, costs] {
            g.link(k, CheckedBy, file)?;
        }
    }
    let key = "retained_page";
    g.add(
        1474,
        key,
        Wire(64),
        "retained grant snapshot visibility alias original bounded page stale",
    )?;
    g.link("task_graph", Offers, key)?;
    for rule in ["host_authority", "pure_runtime", "bounded_context"] {
        g.link(key, Requires, rule)?;
    }
    g.link(key, Excludes, "implicit_write")?;
    for edge in [
        "grant_snapshot.revocation_reply_barrier",
        "grant_snapshot.order_alias_isolation",
        "delivery_index.prefix_page_solver",
    ] {
        g.link(key, Uses, edge)?;
    }
    for (i, file) in [
        "proof/ledger/retained_page.smt2",
        "tests/capabilities/retained_page.rs",
        "source/src/native/octets/retained.rs",
        "source/src/native/duel/columns/access.rs",
        "source/src/native/duel/columns/access/pages.rs",
    ]
    .into_iter()
    .enumerate()
    {
        g.add(
            1475 + i as u16,
            file,
            Check,
            "pinned WTN grant seal page visibility",
        )?;
        g.link(key, CheckedBy, file)?;
        g.link(costs, CheckedBy, file)?;
    }
    let indexed = "indexed_batch";
    let select = "indexed_plan";
    let warm = "resident_costs";
    let heap = "heap_costs";
    g.add(
        1488,
        heap,
        Contract,
        "Rust heap allocation peak retained release evidence by frame independent of RSS",
    )?;
    g.add(
        1480,
        indexed,
        Wire(64),
        "shared argument dictionary row references indexed task preview",
    )?;
    g.add(
        1481,
        select,
        Wire(64),
        "select shortest bytes dictionary column task input budget",
    )?;
    g.add(
        1482,
        warm,
        Contract,
        "warm indexed task preview cost elapsed peak memory identity",
    )?;
    for key in [indexed, select] {
        g.link("task_graph", Offers, key)?;
        g.link(key, Requires, "pure_runtime")?;
        g.link(key, Requires, "bounded_context")?;
        g.link(key, Excludes, "implicit_write")?;
        g.link(key, MeasuredBy, warm)?;
        g.link(key, MeasuredBy, heap)?;
    }
    g.link(select, Uses, indexed)?;
    g.link(select, Uses, plan)?;
    g.link(indexed, Uses, "task_bundle")?;
    for (i, file) in [
        "src/agent/context/tasks/bundle/stream/columns/indexed.rs",
        "tests/capabilities/indexed.rs",
        "proof/ledger/indexed.smt2",
        "source/src/native/duel/columns/resident.rs",
        "source/examples/zyme-meter.rs",
    ]
    .into_iter()
    .enumerate()
    {
        g.add(
            1483 + i as u16,
            file,
            Check,
            "indexed task identity budget warm pair",
        )?;
        for k in [select, indexed, warm] {
            g.link(k, CheckedBy, file)?;
        }
    }
    for (i, file) in [
        "source/src/native/duel/columns/heap.rs",
        "source/examples/zyme-heap.rs",
        "perf/src/meter.rs",
        "proof/ledger/heap.smt2",
        "src/agent/context/tasks/bundle/stream/columns/indexed/keys.rs",
    ]
    .into_iter()
    .enumerate()
    {
        g.add(
            1489 + i as u16,
            file,
            Check,
            "indexed heap accounting lifetime replay",
        )?;
        g.link(heap, CheckedBy, file)?;
        if i >= 3 {
            g.link(indexed, CheckedBy, file)?;
        }
    }
    let positions = "payout_positions";
    g.add(
        1494,
        positions,
        Wire(64),
        "join snapshot receipts claims order origin payment content visibility positions",
    )?;
    g.link("task_graph", Offers, positions)?;
    for rule in ["host_authority", "pure_runtime", "bounded_context"] {
        g.link(positions, Requires, rule)?;
    }
    g.link(positions, Excludes, "implicit_write")?;
    for next in [
        "evidence_recheck.evidence_subject_lookup",
        "consumption_check.payment_fact_projection",
        "consumption_check.receipt_capability_firewall",
    ] {
        g.link(next, Uses, positions)?;
    }
    for (i, file) in [
        "src/octets/payouts.rs",
        "tests/capabilities/position_join.rs",
        "source/src/native/octets/retained/positions.rs",
        "source/src/native/duel/columns/bindings.rs",
        "source/src/native/duel/columns/bindings/proof.rs",
        "source/src/native/duel/columns/bindings/usage.rs",
        "proof/ledger/positions.smt2",
    ]
    .into_iter()
    .enumerate()
    {
        g.add(
            1495 + i as u16,
            file,
            Check,
            "pinned receipt and original replay isolation",
        )?;
        g.link(positions, CheckedBy, file)?;
        g.link(costs, CheckedBy, file)?;
    }
    Ok(())
}
