use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let plan = "commit_order";
    let host = "wtn_commit_order";
    let costs = "commit_order_costs";
    g.add(
        2130,
        plan,
        Wire(64),
        "bind contiguous WTN writes and predicted receipt hashes to one ordered host submission",
    )?;
    g.add(2131,host,Bridge(154,3),"WTN approved ordered commits one process conditional append per revision stop on uncertain receipt or failed flush no retry")?;
    g.add(2132,costs,Contract,"same ordered commits WTN add snapshot versus independent frames versus one authorized sequence")?;
    for parent in [
        "forecast_pin",
        "forecast_chain",
        "commit_effects",
        "task_graph",
    ] {
        g.link(parent, Offers, plan)?;
    }
    g.link(plan, Requires, "pure_runtime")?;
    g.link(plan, Uses, "forecast_limits")?;
    g.link(plan, Uses, "forecast_pin")?;
    g.link(plan, Offers, host)?;
    g.link(host, Uses, plan)?;
    g.link(host, Uses, "forecast_chain")?;
    g.link(host, Requires, "exact_ledger")?;
    g.link(host, Offers, "wtn_event_recovery")?;
    g.link(host, Offers, "forecast_reconcile")?;
    let files = [
        "src/book/fused/history/sequence/order.rs",
        "bridge/src/native/matched/phase/history/order.rs",
        "bridge/src/native/matched/phase/events/tests/order.rs",
        "proof/ledger/commit_order.smt2",
        "tests/capabilities/phase/commit_order.rs",
        "source/src/native/duel/phase/events/sequence/order.rs",
        "src/agent/context/calls/policy/tranche/effects/order.rs",
    ];
    g.add(
        2140,
        "source/src/advance/ordered.rs",
        Check,
        "replay ordered release evidence with exact run and artifact ownership",
    )?;
    for (id, file) in [
        (
            2141,
            "source/src/native/duel/phase/events/sequence/isolation.rs",
        ),
        (2142, "source/examples/meter/series.rs"),
        (
            2143,
            "source/src/native/duel/phase/events/sequence/fixture.rs",
        ),
        (2144, "proof/ledger/series_meter.smt2"),
    ] {
        g.add(
            id,
            file,
            Check,
            "same-child timing and peak RSS with calibrated binary identity",
        )?;
        for k in [plan, host, costs, "forecast_chain", "forecast_replies"] {
            g.link(k, CheckedBy, file)?;
        }
    }
    for (id, path) in (2133..).zip(files) {
        g.add(
            id,
            path,
            Check,
            "ordered submission grant and prefix safety",
        )?;
    }
    for k in [plan, host] {
        g.link(k, MeasuredBy, costs)?;
        for rule in ["host_authority", "verify_before_commit", "bounded_context"] {
            g.link(k, Requires, rule)?;
        }
        for rule in ["implicit_write", "retry_uncertain_write"] {
            g.link(k, Excludes, rule)?;
        }
    }
    for k in [plan, host, costs] {
        g.link(k, CheckedBy, "source/src/advance/ordered.rs")?;
        for f in files.into_iter().chain([
            "src/book/fused/history/sequence.rs",
            "src/book/fused/history.rs",
            "src/book/fused/history/resume.rs",
            "src/book/effects/forecast.rs",
            "src/main.rs",
            "bridge/src/main.rs",
            "bridge/src/native/matched/phase/events.rs",
            "bridge/src/native/matched/phase/events/tests.rs",
            "bridge/src/native/matched/phase/events/tests/sequence.rs",
            "bridge/src/native/matched/phase/history.rs",
            "source/src/native/duel/phase/events/sequence.rs",
            "source/src/native/duel/phase/events/sequence/replies.rs",
            "source/src/native/duel/rules.rs",
            "source/examples/zyme-meter.rs",
            "source/src/native/duel/launch.rs",
            "source/src/native/duel/receipt.rs",
            "source/src/native/duel.rs",
            "source/src/native.rs",
            "ci/source.sh",
            "src/agent/context/calls/policy/tranche/effects.rs",
            "src/agent/context/calls/capabilities/query/show/streaming.rs",
            "src/agent/context/calls/capabilities/query/show/streaming/effects.rs",
            "tests/capabilities/phase/commit.rs",
        ]) {
            g.link(k, CheckedBy, f)?;
        }
    }
    Ok(())
}
