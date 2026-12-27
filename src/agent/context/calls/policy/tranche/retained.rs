use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let scope = "retained_scope";
    let plan = "retained_commit";
    let host = "wtn_retained";
    let costs = "retained_costs";
    g.add(
        1379,
        scope,
        Wire(64),
        "review expanded scope periodic read and atomic writes denied grant mask",
    )?;
    g.add(
        1380,
        plan,
        Wire(64),
        "checked commit and snapshot synthesize compressed output single submission",
    )?;
    g.add(
        1381,
        host,
        Bridge(101, 3),
        "wtn add read retained periodic response once atomic reconcile uncertainty",
    )?;
    g.add(
        1382,
        costs,
        Wire(62),
        "compare matched wtn commit read window time memory cost packed bytes",
    )?;
    g.link("program_scope", Alternative, scope)?;
    g.link("program_commit", Alternative, plan)?;
    g.link("wtn_program", Alternative, host)?;
    g.link("wtn", Offers, host)?;
    g.link("task_graph", Offers, scope)?;
    g.link(scope, Offers, plan)?;
    g.link(scope, Uses, "program_limits")?;
    g.link(plan, Requires, "verify_before_commit")?;
    g.link(plan, Uses, scope)?;
    g.link(plan, Uses, "checked_program")?;
    g.link(plan, Fallback, "program_commit")?;
    g.link(host, Uses, plan)?;
    g.link(host, Requires, "host_authority")?;
    g.link(host, Offers, "period_prefix")?;
    g.link(host, Offers, "period_window")?;
    g.link(host, Uses, costs)?;
    g.link(plan, Uses, costs)?;
    for name in [scope, plan, host, costs] {
        g.link(name, MeasuredBy, "program_route")?;
        g.link(name, Excludes, "implicit_write")?;
        g.link(name, Excludes, "retry_uncertain_write")?;
    }
    for file in ["src/book/program.rs", "proof/ledger/ProgramScope.lean"] {
        for name in [scope, plan, host] {
            g.link(name, CheckedBy, file)?;
        }
    }
    for file in [
        "bridge/src/native/matched.rs",
        "bridge/src/bin/wtn-zyme-program.rs",
        "src/book/period.rs",
        "proof/ledger/Period.smt2",
    ] {
        g.link(host, CheckedBy, file)?;
    }
    for (id, file, names) in [
        (
            1383,
            "src/book/program/retained.rs",
            &[scope, plan, host][..],
        ),
        (1384, "bridge/src/native/matched/retained.rs", &[host]),
        (1385, "proof/ledger/Retained.smt2", &[scope, plan, host]),
        (1386, "ci/retained-proof.sh", &[scope, plan, host]),
        (1387, "ci/retained-check.sh", &[scope, plan, host]),
        (1388, "ci/retained-check.jq", &[scope, plan, host]),
        (1389, "examples/evidence/disk/retained.rs", &[host, costs]),
        (1390, "src/checks/retained.rs", &[costs]),
        (1391, "ci/retained.sh", &[host, costs]),
        (1392, "ci/retained.json", &[scope, plan, host, costs]),
        (1393, "source/src/report/retained.rs", &[costs]),
        (
            1394,
            "tests/capabilities/retained.rs",
            &[scope, plan, host, costs],
        ),
    ] {
        g.add(id, file, Check, "retained commit observation")?;
        for name in names {
            g.link(name, CheckedBy, file)?;
        }
    }
    Ok(())
}
