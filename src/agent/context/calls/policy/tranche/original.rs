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
    let name = "claim_build";
    let snapshot = "verified_snapshot";
    let release = "mcp_release";
    g.add(
        2296,
        release,
        Rule,
        "mcp_release graph MCP issuer latest proof MLDSA87 executable expiry host",
    )?;
    for (id, file) in [
        (2297, "source/src/mcp_release.rs"),
        (2298, "source/src/mcp_release/tests.rs"),
        (2299, "source/tests/mcp_release.rs"),
        (2300, "source/src/tool.rs"),
        (2301, "src/mcp_session.rs"),
        (2302, "mcp.json"),
    ] {
        g.add(id, file, Check, "MCP graph release")?;
        g.link(release, CheckedBy, file)?;
    }
    g.link(release, Excludes, "implicit_write")?;
    g.add(
        1656,
        name,
        Wire(55),
        "claim build compiler cargo library fresh ms peak reuse locked dependencies adapter",
    )?;
    g.add(
        1657,
        snapshot,
        Tool,
        "main CI verify pin report run artifact offline graph MCP snapshot replay",
    )?;
    for (a, rel, b) in [
        ("actions", Offers, name),
        ("claim_host", Uses, name),
        (name, Requires, "ci_reference"),
        (name, Requires, "build_cache"),
        (name, MeasuredBy, "phase_wall"),
        (name, MeasuredBy, "phase_peak"),
        (name, Excludes, "implicit_write"),
        ("source_graph", Offers, snapshot),
        ("advance_batch", Offers, snapshot),
        (snapshot, Uses, name),
        (snapshot, Requires, release),
        (snapshot, Excludes, "implicit_write"),
    ] {
        g.link(a, rel, b)?;
    }
    for (i, file) in [
        "src/actions/claim.rs",
        "source/src/native/claim_build.rs",
        "source/src/native/claim_build/artifacts.rs",
        "source/src/native/claim_build/proof.rs",
        "proof/ledger/claim_build.smt2",
        "ci/claim-build.sh",
        "source/src/report/claim.rs",
        "source/src/advance/snapshot.rs",
        "source/src/report.rs",
        "tests/meta/claim_build.rs",
        "src/agent.rs",
        "source/src/native/claim_build/tests.rs",
    ]
    .into_iter()
    .enumerate()
    {
        g.add(
            1658 + i as u16,
            file,
            Check,
            "claim build verified cargo compiler cost and snapshot",
        )?;
        for node in [name, snapshot] {
            g.link(node, CheckedBy, file)?;
        }
    }
    for file in [
        "ci/selected.sh",
        "ci/ledger-pairs.sh",
        "bridge/claim/Cargo.toml",
        "source/src/native.rs",
        "source/src/plan/work/request.rs",
        "source/src/query/api.rs",
        "src/agent/context/calls/capabilities/query/show/push.rs",
    ] {
        g.link(name, CheckedBy, file)?;
    }
    for file in [
        "source/src/query/api/native.rs",
        "source/src/advance.rs",
        "source/src/advance/archive.rs",
        "source/src/advance/remote.rs",
        "source/src/advance/endpoint.rs",
    ] {
        g.link(snapshot, CheckedBy, file)?;
    }
    let key = "check_runner";
    g.add(
        1670,
        key,
        Wire(55),
        "check runner main revision queue delay ARM64 Linux placement wait CI release host routing",
    )?;
    for (a, r, b) in [
        ("actions", Offers, key),
        ("ci_place", Uses, key),
        (key, Requires, "arm64"),
        (key, Requires, "verify_before_commit"),
        (key, Uses, "linux_arm64"),
        (key, Alternative, "apple_silicon"),
        (key, Excludes, "implicit_write"),
    ] {
        g.link(a, r, b)?;
    }
    for (i, file) in [
        "src/actions/lane.rs",
        "ci/route/placement.rs",
        "ci/route/history.rs",
        "ci/route/jobs.rs",
        "ci/route/clock.rs",
        "ci/cost.json",
        "ci/route.sh",
        "ci/route_test.sh",
        "ci/route/decision_tests.rs",
        "tests/meta/runner.rs",
        "src/actions.rs",
    ]
    .into_iter()
    .enumerate()
    {
        g.add(
            1671 + i as u16,
            file,
            Check,
            "run sha job age previous completion placement",
        )?;
        g.link(key, CheckedBy, file)?;
    }
    for file in [
        "src/agent.rs",
        "ci/route/main.rs",
        "tests/meta.rs",
        "src/agent/context/calls/capabilities/query/show/push.rs",
    ] {
        g.link(key, CheckedBy, file)?;
    }
    Ok(())
}
