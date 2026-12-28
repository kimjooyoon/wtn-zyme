use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let id = "original_build";
    g.add(
        1577,
        id,
        Wire(55),
        "WTN reference build cold verified push binary reuse pair lock toolchain cpu integrity hour",
    )?;
    for (key, rel) in [
        ("ci_reference", Offers),
        ("actions", Uses),
        ("task_graph", Offers),
    ] {
        g.link(key, rel, id)?;
    }
    for dep in [
        "build_cache",
        "verify_before_commit",
        "arm64",
        "exact_ledger",
    ] {
        g.link(id, Requires, dep)?;
    }
    for metric in ["phase_wall", "phase_peak"] {
        g.link(id, MeasuredBy, metric)?;
    }
    for (index, file) in [
        (1578, "ci/ledger-reference.sh"),
        (1579, "ci/ledger-pairs.sh"),
        (1580, "ci/route/original.rs"),
        (1581, "ci/route/main.rs"),
        (1582, "source/src/advance/endpoint.rs"),
        (1583, "src/actions/original.rs"),
        (1584, "source/src/native/duel/original.rs"),
        (1585, "source/src/native/duel/original/proof.rs"),
        (1586, "source/src/native/duel/original/tests.rs"),
        (1587, "proof/ledger/original.smt2"),
        (1588, "source/src/native/duel/scale/build.rs"),
    ] {
        g.add(
            index,
            file,
            Check,
            "original release pair independent verification",
        )?;
        g.link(id, CheckedBy, file)?;
    }
    for file in ["ci/original.sh", "source/src/advance/archive.rs"] {
        g.link(id, CheckedBy, file)?;
    }
    let range = "push_range";
    g.add(
        1632,
        range,
        Wire(55),
        "linear push range batch ancestry before after commit parent changes impact cache",
    )?;
    for node in ["task_graph", "source_graph", "actions"] {
        g.link(node, Offers, range)?;
    }
    g.link(id, Uses, range)?;
    for rule in ["pure_runtime", "bounded_context"] {
        g.link(range, Requires, rule)?;
    }
    g.link(range, Excludes, "implicit_write")?;
    for (i, file) in [
        "src/actions/span.rs",
        "ci/route/push.rs",
        "source/src/change.rs",
        "source/src/change/tests.rs",
        "source/src/replay.rs",
        "source/src/native/duel/receipt.rs",
        "proof/ledger/push_range.smt2",
        "tests/meta/push_range.rs",
        "src/agent/context/calls/capabilities/query/show/push.rs",
    ]
    .into_iter()
    .enumerate()
    {
        g.add(
            1633 + i as u16,
            file,
            Check,
            "push path evidence before reference and changed files",
        )?;
        for node in [id, range] {
            g.link(node, CheckedBy, file)?;
        }
    }
    for file in [
        "ci/route/original.rs",
        "src/actions/original.rs",
        "ci/source.sh",
        "source/src/main.rs",
        "source/src/plan/work/request.rs",
        "source/src/native/duel/original.rs",
        "source/src/query/api.rs",
        "tests/meta.rs",
    ] {
        g.link(range, CheckedBy, file)?;
    }
    Ok(())
}
