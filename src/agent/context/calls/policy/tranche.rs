use super::*;
use std::collections::BTreeSet;
mod period;
mod retained;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let mut names = BTreeSet::new();
    for f in crate::tranche::FAMILIES {
        let files = [Some(f.src), Some(f.test), f.model];
        for (i, file) in files.iter().enumerate() {
            if let Some(path) = file {
                g.add(f.base + 10 + i as u16, path, Check, "decision contract")?;
            }
        }
        for (i, s) in f.steps.iter().enumerate() {
            if s.id != f.base + i as u16
                || s.name.is_empty()
                || s.name.len() > 16
                || !s
                    .name
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c == b'_' || c.is_ascii_digit())
                || !names.insert(s.name)
                || s.fields.len() > 10
            {
                return Err((27, s.id as usize));
            }
            g.add(s.id, s.key, Wire(63), s.tags)?;
            g.link("task_graph", Offers, s.key)?;
            for rule in ["host_authority", "pure_runtime", "bounded_context"] {
                g.link(s.key, Requires, rule)?;
            }
            g.link(s.key, Excludes, "implicit_write")?;
            if let Some(prev) = s.after {
                let prior = f.steps.iter().find(|p| p.id == prev).ok_or((31, 0))?;
                g.link(s.key, Requires, prior.key)?;
            }
            for path in files.into_iter().flatten() {
                g.link(s.key, CheckedBy, path)?;
            }
        }
    }
    let read = "wtn_snapshot_fold";
    g.add(
        796,
        read,
        Bridge(75, 0),
        "wtn snapshot balance ordered cursor exact verified page period 75",
    )?;
    for (id, file) in [
        (797, "proof/ledger/fold.smt2"),
        (798, "bridge/src/native/matched/fold.rs"),
        (799, "ci/read-matrix.sh"),
        (1193, "ci/fold.sh"),
        (1194, "examples/evidence/disk/fold.rs"),
    ] {
        g.add(id, file, Check, "WTN snapshot page period evidence")?;
        g.link(read, CheckedBy, file)?;
    }
    g.link("wtn", Offers, read)?;
    g.link("wtn_snapshot", Alternative, read)?;
    g.link("matched_output", Uses, read)?;
    g.link(read, Uses, "balance_page")?;
    g.link(read, Requires, "host_authority")?;
    g.link(read, MeasuredBy, "view_costs")?;
    g.link(read, Excludes, "implicit_write")?;
    let plan = "cycle_reads";
    let host = "wtn_snapshot_cycle";
    g.add(
        1195,
        plan,
        Wire(64),
        "compile ordered finite repeated balance requests cursor binary pattern",
    )?;
    g.add(
        1196,
        host,
        Bridge(77, 0),
        "wtn snapshot compressed balance binary cycle cursor actor window 77",
    )?;
    g.link("task_graph", Offers, plan)?;
    g.link("wtn", Offers, host)?;
    g.link(plan, Uses, "plan_reads")?;
    g.link(host, Uses, plan)?;
    g.link(read, Alternative, host)?;
    g.link(host, Requires, "host_authority")?;
    g.link(plan, Requires, "pure_runtime")?;
    for key in [plan, host] {
        g.link(key, MeasuredBy, "view_costs")?;
        g.link(key, Excludes, "implicit_write")?;
    }
    for (id, file) in [
        (1197, "src/book/cycle.rs"),
        (1198, "bridge/src/native/matched/cycle.rs"),
        (1199, "ci/cycle-check.sh"),
        (1300, "proof/ledger/cycle.smt2"),
        (1301, "ci/cycle-proof.sh"),
        (1302, "examples/evidence/disk/cycle.rs"),
        (1303, "tests/capabilities/cycle.rs"),
    ] {
        g.add(
            id,
            file,
            Check,
            "binary read program proof and differential checks",
        )?;
        for key in [plan, host] {
            g.link(key, CheckedBy, file)?;
        }
    }
    let batch = "task_bundle";
    let mode = "bundle_costs";
    let cache = "cargo_cache";
    g.add(
        1304,
        batch,
        Wire(71),
        "task batch coalesce deduplicate exact preview pure ordered atomic bounded",
    )?;
    g.add(
        1305,
        mode,
        Wire(62),
        "batch cost paired aggregate elapsed peak no regression",
    )?;
    g.add(
        1306,
        cache,
        Wire(62),
        "cargo disk storage artifacts idle expiry cleanup lock queue profile 3600",
    )?;
    g.link("task_graph", Offers, batch)?;
    g.link("task", Uses, batch)?;
    g.link(batch, Requires, "pure_runtime")?;
    g.link(batch, Requires, "bounded_context")?;
    g.link(batch, Excludes, "implicit_write")?;
    g.link(batch, Alternative, "task")?;
    g.link(mode, Uses, batch)?;
    g.link("checks", Offers, mode)?;
    g.link(mode, MeasuredBy, "view_costs")?;
    g.link(batch, MeasuredBy, "view_costs")?;
    g.link("daemon", Uses, cache)?;
    g.link("checks", Offers, cache)?;
    g.link("build_cache", Uses, cache)?;
    g.link(cache, Requires, "host_authority")?;
    g.link(batch, CheckedBy, "src/agent/context/tasks/execution.rs")?;
    for (id, file, owner) in [
        (1307, "src/agent/context/tasks/bundle.rs", batch),
        (1308, "tests/capabilities/bundle.rs", batch),
        (1309, "proof/ledger/bundle.smt2", batch),
        (1310, "ci/bundle-check.sh", batch),
        (1311, "source/src/native/bundle.rs", batch),
        (1312, "ci/bundle-proof.sh", batch),
        (1313, "src/checks/bundle.rs", mode),
        (1314, "examples/evidence/bundle.rs", mode),
        (1315, "ci/bundle.json", mode),
        (1316, "ci/bundle.sh", mode),
        (1317, "src/checks/cache.rs", cache),
        (1318, "src/checks/queue/worker.rs", cache),
    ] {
        g.add(id, file, Check, "native batch cache contract")?;
        g.link(owner, CheckedBy, file)?;
    }
    let fast = "stream_bundle";
    let compare = "stream_costs";
    let stamp = "ci_recent";
    g.add(
        1319,
        fast,
        Wire(71),
        "stream exact task batch ordered bytes duplicate atomic input compact",
    )?;
    g.add(
        1320,
        compare,
        Wire(62),
        "task same batch comparison eager stream memory observation",
    )?;
    g.add(
        1321,
        stamp,
        Wire(55),
        "WTN verified last use build cache age renewal immutable slot",
    )?;
    for (a, rel, b) in [
        (batch, Offers, fast),
        (fast, Requires, batch),
        (fast, Requires, "bounded_context"),
        (fast, Excludes, "implicit_write"),
        (fast, MeasuredBy, "view_costs"),
        (compare, MeasuredBy, "view_costs"),
        (compare, Uses, fast),
        (compare, Uses, mode),
        ("checks", Offers, compare),
        ("ci_reference", Offers, stamp),
        (stamp, Requires, "ci_reference"),
        (stamp, Requires, "host_authority"),
        (stamp, MeasuredBy, "phase_wall"),
        (stamp, CheckedBy, "src/actions/references.rs"),
        (stamp, CheckedBy, "tests/meta/references.rs"),
        (stamp, CheckedBy, "ci/references.sh"),
        (fast, CheckedBy, "src/agent/context.rs"),
        (fast, CheckedBy, "src/main.rs"),
        (fast, CheckedBy, "src/agent/context/tasks/bundle.rs"),
    ] {
        g.link(a, rel, b)?;
    }
    for (id, file, owner) in [
        (1322, "src/agent/context/tasks/bundle/stream.rs", fast),
        (1323, "src/transport.rs", fast),
        (1324, "proof/ledger/stream.smt2", fast),
        (1325, "ci/stream-proof.sh", fast),
        (1326, "ci/stream-check.sh", fast),
        (1327, "source/src/native/stream.rs", fast),
        (1328, "src/checks/stream.rs", compare),
        (1329, "ci/stream.json", compare),
        (1330, "ci/stream.sh", compare),
        (1331, "examples/evidence/stream.rs", compare),
        (1332, "ci/renew.sh", stamp),
    ] {
        g.add(id, file, Check, "bounded execution evidence")?;
        g.link(owner, CheckedBy, file)?;
    }
    let external = "external_listed";
    g.add(
        1333,
        external,
        Wire(65),
        "needs diff paid external principal listed cost owner requote",
    )?;
    for (a, rel, b) in [
        ("task_graph", Offers, external),
        ("quote_slots", Offers, external),
        (external, Uses, "quote_slots"),
        (external, Requires, "exact_ledger"),
        (external, Requires, "host_authority"),
        (external, Requires, "pure_runtime"),
        (external, Excludes, "implicit_write"),
        (external, Excludes, "retry_uncertain_write"),
    ] {
        g.link(a, rel, b)?;
    }
    for (id, file) in [
        (1334, "src/checks/supply/external.rs"),
        (1335, "tests/checks/external.rs"),
        (1336, "proof/ledger/External.smt2"),
        (1337, "ci/external-proof.sh"),
        (1338, "ci/external-check.sh"),
        (1339, "ci/external.sh"),
        (1340, "ci/external.json"),
    ] {
        g.add(id, file, Check, "external listed refinement")?;
        g.link(external, CheckedBy, file)?;
    }
    let usage = "cargo_footprint";
    g.add(
        1341,
        usage,
        Wire(62),
        "disk footprint allocated capacity cache largest build busy bytes",
    )?;
    g.link(cache, Offers, usage)?;
    g.link(usage, Requires, cache)?;
    g.link(usage, Requires, "host_authority")?;
    g.link(usage, Excludes, "implicit_write")?;
    g.link(usage, CheckedBy, "src/checks/cache.rs")?;
    for (id, file) in [
        (1342, "src/checks/footprint.rs"),
        (1343, "src/checks/cache/scan.rs"),
        (1344, "src/checks/cache/report_tests.rs"),
        (1345, "tests/checks/footprint.rs"),
    ] {
        g.add(id, file, Check, "bounded disk usage analysis")?;
        g.link(usage, CheckedBy, file)?;
    }
    for (id, file) in [(1346, "ci/record-set.sh"), (1347, "ci/record-set-test.sh")] {
        g.add(
            id,
            file,
            Check,
            "single archive source plan checkpoint replay",
        )?;
        g.link("source_graph", CheckedBy, file)?;
    }
    g.link("source_graph", CheckedBy, "ci/record.sh")?;
    let totals = "resale_totals";
    g.add(
        1348,
        totals,
        Wire(62),
        "trial sum resale prior receipt counts by sale read evidence unverified",
    )?;
    g.link("source_graph", Offers, totals)?;
    g.link(totals, Requires, "host_authority")?;
    g.link(totals, Excludes, "implicit_write")?;
    for (id, file) in [
        (1349, "src/checks/resale.rs"),
        (1350, "tests/checks/resale.rs"),
        (1351, "ci/resale.sh"),
        (1352, "ci/resale-proof.sh"),
        (1353, "proof/ledger/Resale.smt2"),
        (1354, "ci/original.sh"),
        (1355, "ci/original-pin.jq"),
        (1356, "ci/resale-record.sh"),
        (1357, "ci/resale.json"),
    ] {
        g.add(id, file, Check, "prior receipt partition and aggregate")?;
        g.link(totals, CheckedBy, file)?;
    }
    for (id, name, tags, owner) in [
        (
            1395,
            "tool_match",
            "reuse duplicate before create cold task plan shape exact dormant pattern",
            "task",
        ),
        (
            1396,
            "session_start",
            "recent active calls help onboarding bounded hidden discovery",
            "find",
        ),
        (
            1397,
            "native_matrix",
            "rust batch stream verification cli matrix guard synthetic replay",
            "source_graph",
        ),
        (
            1398,
            "advance_batch",
            "github actions main check minimum pending evidence decision",
            "source_graph",
        ),
    ] {
        g.add(id, name, Tool, tags)?;
        g.link(owner, Offers, name)?;
        g.link(name, Excludes, "implicit_write")?;
    }
    for (id, file, owner) in [
        (1399, "src/agent/context/tasks/index.rs", "tool_match"),
        (1400, "tests/context/onboarding.rs", "session_start"),
        (1401, "source/src/native.rs", "native_matrix"),
        (1402, "source/src/native/bundle/vectors.rs", "native_matrix"),
        (1403, "source/src/native/renew.rs", "native_matrix"),
        (1404, "source/src/advance.rs", "advance_batch"),
        (1405, "source/src/advance/tests.rs", "advance_batch"),
        (1406, "source/src/advance/checkpoint.rs", "advance_batch"),
        (1407, "source/src/advance/archive.rs", "advance_batch"),
        (1408, "source/src/advance/remote.rs", "advance_batch"),
        (
            1409,
            "source/src/advance/checkpoint/tests.rs",
            "advance_batch",
        ),
    ] {
        g.add(id, file, Check, "native task registry and batch control")?;
        g.link(owner, CheckedBy, file)?;
    }
    g.link(
        "session_start",
        CheckedBy,
        "src/agent/context/tasks/index.rs",
    )?;
    g.link("tool_match", CheckedBy, "tests/context/onboarding.rs")?;
    g.link("native_matrix", CheckedBy, "source/src/native/bundle.rs")?;
    g.link("native_matrix", CheckedBy, "source/src/native/stream.rs")?;
    period::attach(g)?;
    retained::attach(g)
}
