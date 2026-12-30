use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let key = "commit_effects";
    g.add(2070, key, Wire(64), "WTN preflight least privilege missing permission grant mask bounds view statement bytes smaller frame seal compare before append")?;
    g.link("task_graph", Offers, key)?;
    g.link("ledger_decision", Offers, key)?;
    g.link(key, Offers, "event_resume")?;
    for plan in [
        "commit_events",
        "commit_windows",
        "commit_window_program",
        "commit_matrix",
        "commit_snapshot",
    ] {
        g.link(plan, Offers, key)?;
        g.link(key, Uses, plan)?;
    }
    for (_, _, _, _, host) in &crate::book::decision::TABLES[..5] {
        g.link(host, Offers, key)?;
    }
    for rule in [
        "pure_runtime",
        "bounded_context",
        "host_authority",
        "verify_before_commit",
    ] {
        g.link(key, Requires, rule)?;
    }
    for rule in ["implicit_write", "retry_uncertain_write"] {
        g.link(key, Excludes, rule)?;
    }
    let files = [
        "src/book/effects.rs",
        "src/book/effects/compact.rs",
        "src/agent/context/calls/policy/tranche/effects.rs",
        "src/agent/context/calls/capabilities/query/show/streaming/effects.rs",
        "tests/capabilities/phase/effects.rs",
        "bridge/src/native/matched/phase/events/tests/effects.rs",
        "proof/ledger/commit_effects.smt2",
    ];
    for (id, file) in (2071..).zip(files) {
        g.add(
            id,
            file,
            Check,
            "exact event grant projection and authorized wire size choice",
        )?;
    }
    for file in files.into_iter().chain([
        "src/book.rs",
        "src/book/post.rs",
        "src/book/fused/events.rs",
        "src/agent/context/calls/policy/tranche.rs",
        "src/agent/context/tasks.rs",
        "src/agent/context/calls/capabilities/query/show/streaming.rs",
        "tests/capabilities/phase/commit.rs",
        "bridge/src/native/matched/phase/events.rs",
        "bridge/src/native/matched/phase/events/tests.rs",
        "source/src/native/duel/rules.rs",
    ]) {
        g.link(key, CheckedBy, file)?;
    }
    let stage = "commit_stage";
    g.add(2080,stage,Wire(64),"single compilation approval grant selection recovery persist before frame release raw WTN staged effect acknowledgement")?;
    for parent in [key, "task_graph", "event_resume"] {
        g.link(parent, Offers, stage)?;
    }
    for dep in [key, "event_resume", "event_recovery"] {
        g.link(stage, Uses, dep)?;
    }
    for rule in [
        "host_authority",
        "bounded_context",
        "verify_before_commit",
        "pure_runtime",
    ] {
        g.link(stage, Requires, rule)?;
    }
    for rule in ["implicit_write", "retry_uncertain_write"] {
        g.link(stage, Excludes, rule)?;
    }
    let added = [
        "src/book/effects/stage.rs",
        "tests/capabilities/phase/commit_stage.rs",
        "proof/ledger/commit_stage.smt2",
    ];
    for (id, file) in (2081..).zip(added) {
        g.add(
            id,
            file,
            Check,
            "retained event draft release and recovery acknowledgement",
        )?;
    }
    for path in added.into_iter().chain(files).chain([
        "src/main.rs",
        "src/transport.rs",
        "src/book/fused/events.rs",
        "src/book/fused/history/resume.rs",
        "src/book/fused/snapshot/stage.rs",
        "tests/capabilities/phase/commit.rs",
        "source/src/native/duel/rules.rs",
    ]) {
        g.link(stage, CheckedBy, path)?;
    }
    Ok(())
}
