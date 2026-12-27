use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let plan = "period_reads";
    let host = "wtn_snapshot_period";
    let window = "period_window";
    let costs = "period_costs";
    g.add(
        1358,
        plan,
        Wire(64),
        "select repeated snapshot response bytes compressed cycle cursor",
    )?;
    g.add(
        1359,
        host,
        Bridge(98, 0),
        "wtn balance read packed periodic snapshot rows single revision",
    )?;
    g.add(
        1360,
        window,
        Bridge(99, 0),
        "decode packed snapshot offset bounded window byte budget",
    )?;
    g.add(
        1361,
        costs,
        Wire(62),
        "compare decode cost serial time memory response bytes 31",
    )?;
    g.link("task_graph", Offers, plan)?;
    g.link("wtn", Offers, host)?;
    g.link("wtn_snapshot_cycle", Alternative, host)?;
    g.link("cycle_reads", Alternative, plan)?;
    g.link(plan, Uses, "cycle_reads")?;
    g.link(plan, Requires, "pure_runtime")?;
    g.link(host, Requires, "host_authority")?;
    g.link(host, Uses, plan)?;
    g.link(host, Offers, window)?;
    g.link(window, Uses, host)?;
    g.link(costs, MeasuredBy, "view_costs")?;
    for key in [plan, host, window] {
        g.link(key, MeasuredBy, "view_costs")?;
        g.link(key, Uses, costs)?;
        g.link(key, Excludes, "implicit_write")?;
    }
    g.link(plan, CheckedBy, "src/book/cycle.rs")?;
    g.link(host, CheckedBy, "bridge/src/native/matched/cycle.rs")?;
    g.link(window, CheckedBy, "bridge/src/native/matched/cycle.rs")?;
    g.link(costs, CheckedBy, "examples/evidence/disk/cycle.rs")?;
    for (id, file, keys) in [
        (1362, "src/book/period.rs", &[plan, host, window][..]),
        (1363, "src/checks/period.rs", &[costs]),
        (1364, "proof/ledger/Period.smt2", &[plan, host, window]),
        (1365, "ci/period.sh", &[costs]),
        (1366, "ci/period-proof.sh", &[plan, host, window]),
        (1367, "ci/period-check.sh", &[plan, host, window]),
        (1368, "ci/period-check.jq", &[plan, host, window]),
        (1369, "ci/period.json", &[plan, host, window, costs]),
        (
            1370,
            "tests/capabilities/period.rs",
            &[plan, host, window, costs],
        ),
        (1371, "source/src/report/period.rs", &[costs]),
    ] {
        g.add(id, file, Check, "periodic snapshot verification")?;
        for key in keys {
            g.link(key, CheckedBy, file)?;
        }
    }
    let prefix = "period_prefix";
    g.add(
        1372,
        prefix,
        Bridge(100, 0),
        "adaptive maximal context byte budget packed snapshot cursor prefix",
    )?;
    g.link(window, Alternative, prefix)?;
    g.link(host, Offers, prefix)?;
    g.link(prefix, Uses, host)?;
    g.link(prefix, Excludes, "implicit_write")?;
    for file in [
        "src/book/period.rs",
        "bridge/src/native/matched/cycle.rs",
        "tests/capabilities/period.rs",
    ] {
        g.link(prefix, CheckedBy, file)?;
    }
    for (id, file) in [
        (1373, "src/book/period/prefix.rs"),
        (1374, "proof/ledger/Prefix.smt2"),
        (1375, "ci/prefix-proof.sh"),
        (1376, "ci/prefix.sh"),
        (1377, "ci/prefix.json"),
        (1378, "source/src/report/prefix.rs"),
    ] {
        g.add(id, file, Check, "bounded periodic cursor")?;
        g.link(prefix, CheckedBy, file)?;
    }
    g.link(costs, CheckedBy, "source/src/report/prefix.rs")?;
    Ok(())
}
