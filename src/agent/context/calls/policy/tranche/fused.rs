use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let plan = "commit_scatter";
    let host = "wtn_commit_scatter";
    let costs = "commit_scatter_costs";
    g.add(
        1442,
        plan,
        Wire(64),
        "compile binary add write read irregular balance revision program kernel",
    )?;
    g.add(
        1443,
        host,
        Bridge(104, 3),
        "wtn atomic commit pinned poststate snapshot ordered balances scattered cursors",
    )?;
    g.add(
        1444,
        costs,
        Contract,
        "compare add snapshot prepared text binary time peak RSS bytes held out",
    )?;
    g.link("task_graph", Offers, plan)?;
    g.link("wtn", Offers, host)?;
    g.link("commit_view", Alternative, plan)?;
    g.link("wtn_commit_view", Alternative, host)?;
    g.link(plan, Uses, "scatter_reads")?;
    g.link(plan, CheckedBy, "src/main.rs")?;
    g.link(plan, Uses, "plan_writes")?;
    g.link(plan, Requires, "pure_runtime")?;
    g.link(host, Uses, plan)?;
    g.link(host, Requires, "host_authority")?;
    g.link(host, Requires, "verify_before_commit")?;
    g.link(host, Requires, "exact_ledger")?;
    for key in [plan, host] {
        g.link(key, MeasuredBy, costs)?;
        g.link(key, Requires, "bounded_context")?;
        g.link(key, Excludes, "implicit_write")?;
        g.link(key, Excludes, "retry_uncertain_write")?;
    }
    for (id, file) in [
        (1445, "src/book/fused.rs"),
        (1452, "src/agent/commit.rs"),
        (1453, "source/src/native/duel/fused/run.rs"),
        (1454, "src/book/post/input.rs"),
        (1446, "bridge/src/native/matched/scatter/commit.rs"),
        (1447, "tests/capabilities/fused.rs"),
        (1448, "proof/ledger/fused.smt2"),
        (1449, "source/src/native/duel/fused.rs"),
        (1450, "bridge/src/native/matched/scatter/commit/tests.rs"),
        (1451, "source/src/native/duel/fused/controls.rs"),
    ] {
        g.add(
            id,
            file,
            Check,
            "exact ordered writes retained balance scope revision commit replay",
        )?;
        for key in [plan, host, costs] {
            g.link(key, CheckedBy, file)?;
        }
    }
    Ok(())
}
