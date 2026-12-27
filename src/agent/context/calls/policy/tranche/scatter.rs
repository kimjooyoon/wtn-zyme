use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let plan = "scatter_reads";
    let host = "wtn_snapshot_scatter";
    g.add(1432,plan,Wire(64),"irregular repeated balance queries dictionary binary pinned snapshot deduplicate cursor order revision")?;
    g.add(
        1433,
        host,
        Bridge(103, 0),
        "wtn snapshot balance shared rows read only scattered positions address grant scope 103",
    )?;
    g.link("task_graph", Offers, plan)?;
    g.link("wtn", Offers, host)?;
    g.link("cycle_reads", Alternative, plan)?;
    g.link("wtn_snapshot_fold", Alternative, host)?;
    g.link(plan, Requires, "pure_runtime")?;
    g.link(host, Requires, "host_authority")?;
    g.link(host, Uses, plan)?;
    let costs = "scatter_costs";
    g.add(
        1441,
        costs,
        Contract,
        "WTN prepared scatter plan latency peak RSS time fit full response bytes",
    )?;
    for name in [plan, host] {
        g.link(name, MeasuredBy, costs)?;
        g.link(name, Requires, "bounded_context")?;
        g.link(name, Excludes, "implicit_write")?;
        g.link(name, Excludes, "retry_uncertain_write")?;
    }
    for (id, file) in [
        (1434, "src/book/scatter.rs"),
        (1435, "src/book/scatter/tests.rs"),
        (1436, "bridge/src/native/matched/scatter.rs"),
        (1437, "bridge/src/native/matched/scatter/tests.rs"),
        (1438, "proof/ledger/scatter.smt2"),
        (1439, "source/src/native/duel/scatter.rs"),
        (1440, "tests/capabilities/scatter.rs"),
    ] {
        g.add(
            id,
            file,
            Check,
            "pinned scatter interval identity replay comparison",
        )?;
        for name in [plan, host, costs] {
            g.link(name, CheckedBy, file)?;
        }
    }
    Ok(())
}
