use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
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
        (
            1410,
            "parallel_work",
            "agent lanes priority batch scheduler pack parallel elapsed regression affected checks",
            "source_graph",
        ),
    ] {
        g.add(id, name, Tool, tags)?;
        g.link(owner, Offers, name)?;
        g.link(name, Excludes, "implicit_write")?;
    }
    for (id, file, owner) in [
        (
            1968,
            "src/agent/context/calls/capabilities/query/via.rs",
            "session_start",
        ),
        (1969, "tests/context/via.rs", "session_start"),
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
        (1411, "source/src/plan/work.rs", "parallel_work"),
        (1412, "source/src/plan/work/pack.rs", "parallel_work"),
        (1413, "source/src/plan/work/checks.rs", "parallel_work"),
        (1414, "source/src/plan/work/speed.rs", "parallel_work"),
        (1415, "source/src/plan/work/request.rs", "parallel_work"),
        (1416, "tests/context/expiry.rs", "session_start"),
        (1417, "tests/context/tool_budget.rs", "tool_match"),
        (1418, "tests/context/tool_identity.rs", "tool_match"),
        (1419, "source/src/plan/work/refill.rs", "parallel_work"),
        (1420, "src/checks/queue/enroll.rs", "parallel_work"),
        (1421, "src/checks/queue/receipt.rs", "parallel_work"),
        (1422, "source/src/native/queue.rs", "parallel_work"),
        (1423, "source/src/native/enrollment.rs", "parallel_work"),
        (1424, "source/src/native/trial.rs", "local_trial"),
        (1425, "source/src/native/trial/runner.rs", "local_trial"),
        (1426, "source/src/native/trial/choice.rs", "local_trial"),
        (
            1427,
            "source/src/native/trial/validate.rs",
            "trial_arguments",
        ),
        (1428, "source/src/native/trial/grid.rs", "trial_arguments"),
        (1429, "source/src/native/trial/schema.rs", "trial_arguments"),
        (1430, "source/src/record.rs", "advance_batch"),
        (
            1431,
            "src/agent/context/calls/policy/tranche/tools.rs",
            "tool_match",
        ),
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
    g.link("tool_match", CheckedBy, "src/agent/context/tasks.rs")?;
    for owner in ["find", "tool_match"] {
        for path in [
            "src/agent/context/calls/capabilities/query/via.rs",
            "tests/context/via.rs",
        ] {
            g.link(owner, CheckedBy, path)?;
        }
    }
    g.link("parallel_work", Uses, "advance_batch")?;
    g.link("parallel_work", Uses, "queue")?;
    g.link("native_matrix", CheckedBy, "source/src/native/bundle.rs")?;
    g.link("native_matrix", CheckedBy, "source/src/native/stream.rs")?;
    g.link("native_matrix", CheckedBy, "source/src/record.rs")?;
    g.link("trial_frames", CheckedBy, "source/src/native/queue.rs")?;
    g.link("trial_arguments", CheckedBy, "source/src/native/trial.rs")?;
    Ok(())
}
