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
    Ok(())
}
