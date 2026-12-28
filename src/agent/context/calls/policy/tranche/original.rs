use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let id = "original_build";
    g.add(
        1577,
        id,
        Wire(55),
        "WTN reference build cold parent binary reuse pair lock toolchain cpu integrity hour",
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
    Ok(())
}
