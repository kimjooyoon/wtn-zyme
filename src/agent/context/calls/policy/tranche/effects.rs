use super::*;
mod order;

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
    let trial = "commit_forecast";
    let compare = "forecast_match";
    g.add(2090,trial,Bridge(149,0),"WTN dry run predict before submission simulate approved ledger in memory preview receipt phase reply no store")?;
    g.add(2091,compare,Wire(64),"WTN compare observed response revision bytes with prediction mismatch mask no settlement evidence")?;
    for parent in [key, stage, "wtn", "ledger_decision"] {
        g.link(parent, Offers, trial)?;
    }
    g.link(trial, Offers, compare)?;
    g.link(compare, Uses, trial)?;
    g.link(compare, Offers, "event_resume")?;
    for dep in [
        key,
        "commit_events",
        "commit_windows",
        "commit_window_program",
        "commit_matrix",
        "commit_snapshot",
    ] {
        g.link(trial, Uses, dep)?;
    }
    let forecast = [
        "src/book/effects/forecast.rs",
        "bridge/src/native/matched/phase/events/forecast.rs",
        "tests/capabilities/phase/commit_forecast.rs",
        "proof/ledger/commit_forecast.smt2",
    ];
    for (id, file) in (2092..).zip(forecast) {
        g.add(
            id,
            file,
            Check,
            "bounded unsigned projection and independent exact observation comparison",
        )?;
    }
    for k in [trial, compare] {
        for rule in ["bounded_context", "host_authority", "verify_before_commit"] {
            g.link(k, Requires, rule)?;
        }
        for rule in ["implicit_write", "retry_uncertain_write"] {
            g.link(k, Excludes, rule)?;
        }
        for file in forecast.into_iter().chain([
            "src/book/effects.rs",
            "src/book/fused/events.rs",
            "src/main.rs",
            "bridge/src/main.rs",
            "bridge/src/judgment.rs",
            "bridge/src/native/matched/phase/events.rs",
            "bridge/src/native/matched/phase/events/session.rs",
            "bridge/src/native/matched/phase/events/tests/effects.rs",
            "src/agent/context/calls/capabilities/query/show/streaming.rs",
            "src/agent/context/calls/capabilities/query/show/streaming/effects.rs",
            "src/agent/context/calls/policy/tranche/effects.rs",
            "source/src/native/duel/rules.rs",
            "tests/capabilities/phase/commit.rs",
        ]) {
            g.link(k, CheckedBy, file)?;
        }
    }
    let record = "forecast_record";
    let pin = "forecast_pin";
    let replay = "forecast_reconcile";
    g.add(
        2100,
        record,
        Bridge(151, 0),
        "pin WTN prediction to original evaluator binary revision fixed record before submission",
    )?;
    g.add(
        2101,
        pin,
        Wire(64),
        "verify ordered records same evaluator compile recovery transcript fingerprint",
    )?;
    g.add(2102,replay,Bridge(150,0),"reconstruct lost replies after interruption historical post revision and current head one pass independent observation only")?;
    for (parent, next) in [
        (trial, record),
        (record, pin),
        (pin, replay),
        (compare, replay),
        ("event_resume", replay),
        ("history_join", replay),
        ("wtn", replay),
    ] {
        g.link(parent, Offers, next)?;
    }
    g.link(record, Uses, trial)?;
    g.link(pin, Uses, record)?;
    for dep in [pin, "event_history", "event_resume", compare] {
        g.link(replay, Uses, dep)?;
    }
    let checks = [
        "src/book/fused/history/reconcile.rs",
        "bridge/src/native/matched/phase/events/tests/reconcile.rs",
        "source/src/native/duel/phase/events/corpus/reconcile.rs",
        "tests/capabilities/phase/forecast_reconcile.rs",
        "proof/ledger/forecast_reconcile.smt2",
    ];
    for (id, path) in (2103..).zip(checks) {
        g.add(
            id,
            path,
            Check,
            "pinned history same reply and independent read only recovery",
        )?;
    }
    for k in [record, pin, replay] {
        for rule in ["bounded_context", "host_authority", "verify_before_commit"] {
            g.link(k, Requires, rule)?;
        }
        for rule in ["implicit_write", "retry_uncertain_write"] {
            g.link(k, Excludes, rule)?;
        }
        for path in checks.into_iter().chain(forecast).chain([
            "src/book/fused/history.rs",
            "src/main.rs",
            "bridge/src/main.rs",
            "bridge/src/judgment.rs",
            "bridge/src/native/matched/phase/history.rs",
            "bridge/src/native/matched/phase/events/tests.rs",
            "bridge/src/native/matched/phase/events/tests/effects.rs",
            "source/src/native/duel/phase/events/corpus.rs",
            "source/src/native/duel/rules.rs",
            "src/agent/context/calls/capabilities/query/show/streaming.rs",
            "src/agent/context/calls/capabilities/query/show/streaming/effects.rs",
            "src/agent/context/calls/policy/tranche/effects.rs",
            "tests/capabilities/phase/commit.rs",
        ]) {
            g.link(k, CheckedBy, path)?;
        }
    }
    let shape = "forecast_limits";
    let chain = "forecast_chain";
    g.add(2110,shape,Wire(64),"WTN compile aggregate verb mask logical positions claim limits from contiguous approved projections one compact quote")?;
    g.add(2111,chain,Bridge(152,0),"WTN batch simulate successive commits one evaluator one replay no storage complete ordered prediction records before submission")?;
    for (parent, next) in [
        ("event_history", shape),
        ("history_join", shape),
        (trial, shape),
        (record, shape),
        (shape, chain),
        (chain, pin),
    ] {
        g.link(parent, Offers, next)?;
    }
    g.link(shape, Uses, "event_history")?;
    g.link(chain, Uses, shape)?;
    g.link(chain, Uses, record)?;
    let paths = [
        "src/book/fused/history/sequence.rs",
        "bridge/src/native/matched/phase/events/tests/sequence.rs",
        "tests/capabilities/phase/forecast_chain.rs",
        "proof/ledger/forecast_chain.smt2",
        "source/src/native/duel/phase/events/sequence.rs",
    ];
    for (id, path) in (2112..).zip(paths) {
        g.add(
            id,
            path,
            Check,
            "ordered forecast prefix verifier and atomic withheld output",
        )?;
    }
    let range = "forecast_range";
    let replies = "forecast_replies";
    g.add(2120,range,Wire(64),"WTN bound one byte window of lost replies by saved transcript read plan and head before restart")?;
    g.add(2121,replies,Bridge(153,0),"WTN recover exact receipt and view bytes after interruption verify every prefix and current revision before release")?;
    for from in [pin, replay, chain, "event_history"] {
        g.link(from, Offers, range)?;
    }
    g.link(range, Uses, pin)?;
    g.link(range, Offers, replies)?;
    for dep in [range, replay, "event_history"] {
        g.link(replies, Uses, dep)?;
    }
    let projection = [
        "src/book/fused/history/reconcile/page.rs",
        "bridge/src/native/matched/phase/events/tests/replies.rs",
        "tests/capabilities/phase/forecast_replies.rs",
        "proof/ledger/forecast_replies.smt2",
        "source/src/native/duel/phase/events/sequence/replies.rs",
    ];
    for (id, path) in (2122..).zip(projection) {
        g.add(
            id,
            path,
            Check,
            "verified byte window and interrupted WTN effect replay",
        )?;
    }
    for k in [shape, chain, range, replies] {
        if k == range || k == replies {
            for path in projection {
                g.link(k, CheckedBy, path)?;
            }
        }
        for rule in [
            "bounded_context",
            "host_authority",
            "verify_before_commit",
            "pure_runtime",
        ] {
            g.link(k, Requires, rule)?;
        }
        for rule in ["implicit_write", "retry_uncertain_write"] {
            g.link(k, Excludes, rule)?;
        }
        for file in paths.into_iter().chain([
            "src/book/fused/history.rs",
            "src/book/fused/history/reconcile.rs",
            "src/book/fused/events.rs",
            "src/book/effects/forecast.rs",
            "src/main.rs",
            "bridge/src/main.rs",
            "bridge/src/judgment.rs",
            "bridge/src/native/matched/phase/history.rs",
            "bridge/src/native/matched/phase/events.rs",
            "bridge/src/native/matched/phase/events/forecast.rs",
            "bridge/src/native/matched/phase/events/tests.rs",
            "source/src/native/duel/phase/events/corpus/reconcile.rs",
            "source/src/native/duel/phase/events.rs",
            "source/src/native/duel.rs",
            "source/src/native.rs",
            "ci/source.sh",
            "source/src/native/duel/rules.rs",
            "src/agent/context/calls/capabilities/query/show/streaming.rs",
            "src/agent/context/calls/capabilities/query/show/streaming/effects.rs",
            "src/agent/context/calls/policy/tranche/effects.rs",
            "tests/capabilities/phase/commit.rs",
        ]) {
            g.link(k, CheckedBy, file)?;
        }
    }
    order::attach(g)
}
