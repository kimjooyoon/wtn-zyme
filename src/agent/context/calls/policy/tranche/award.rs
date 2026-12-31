use super::*;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let review = "reward.review_revision";
    let program = "reward.review_program";
    let batch = "reward.review_batch";
    g.link("wtn", Offers, review)?;
    g.link(review, Offers, program)?;
    g.link(program, Offers, batch)?;
    g.link(program, Uses, "compile")?;
    for (id, path) in [
        (2172, "proof/ledger/award.smt2"),
        (2173, "tests/original/review_rule.rs"),
        (2174, "src/equivalence/award.rs"),
        (2178, "src/equivalence.rs"),
        (2179, "src/tranche.rs"),
        (2180, "src/agent/context/calls/policy/tranche/award.rs"),
        (2183, "src/kernel.rs"),
        (2184, "src/kernel/projector.rs"),
        (2185, "src/kernel/projector/certify.rs"),
        (2186, "src/kernel/projector/tests.rs"),
        (2191, "src/kernel/arm.rs"),
    ] {
        g.add(
            id,
            path,
            Check,
            "WTN review projection and compiled transition equivalence",
        )?;
        for k in [review, program, batch] {
            g.link(k, CheckedBy, path)?;
        }
    }
    for k in [review, program, batch] {
        g.link(k, Excludes, "retry_uncertain_write")?;
        for path in [
            "source/src/native/duel/rules.rs",
            "source/src/change.rs",
            "src/lib.rs",
            "tests/capabilities.rs",
            "src/agent/context/calls/policy/tranche.rs",
        ] {
            g.link(k, CheckedBy, path)?;
        }
    }
    let cost = "review_projection_costs";
    g.add(
        2175,
        cost,
        Contract,
        "wtn-zyme-source 12 11 pair or lane sha run review-cost.json WTN kernel batch projector proof setup p95 heap bytes host recipe executable drift image_B ci_image_limit_B",
    )?;
    g.add(2176, "ci/review.sh", Check, "pinned review comparison")?;
    g.add(
        2177,
        "bridge/examples/review-cost.rs",
        Check,
        "direct review_ir samples verified against the agent task",
    )?;
    for (id, file) in [
        (2181, "source/src/advance/award.rs"),
        (2182, "source/src/advance/award/series.rs"),
        (2187, "source/src/advance/award/choice.rs"),
        (2188, "source/src/advance/award/choice/tests.rs"),
        (2189, "source/src/advance/repeat.rs"),
        (2190, "source/src/plan.rs"),
    ] {
        g.add(id, file, Check, "WTN rule measurements and replay")?;
        g.link(cost, CheckedBy, file)?;
    }
    for file in [
        "src/award.rs",
        "src/lib.rs",
        "tests/capabilities/award.rs",
        "src/kernel.rs",
        "src/kernel/arm.rs",
        "source/src/advance.rs",
        "source/src/advance/remote.rs",
        "source/src/native/duel/original.rs",
        "source/src/native/duel/columns/samples.rs",
        "source/src/native/duel/choice.rs",
        "source/src/advance/archive.rs",
        "ci/source.sh",
        "ci/review.sh",
        "bridge/examples/review-cost.rs",
        "perf/src/meter.rs",
    ] {
        g.link(cost, CheckedBy, file)?;
    }
    for k in [review, program, batch] {
        g.link(k, MeasuredBy, cost)?;
    }
    let preview = "reward.discovery_check";
    let ir = "reward.discovery_program";
    g.link("wtn", Offers, preview)?;
    g.link(preview, Offers, ir)?;
    g.link(ir, Uses, "compile")?;
    let metric = "discovery_projection_costs";
    g.add(2192, metric, Contract, "wtn-zyme-source 12 11 order [report_sha256] compares WTN scan and indexed ordered projections from paired CI, synthetic only")?;
    for key in [preview, ir] {
        g.link(key, Excludes, "retry_uncertain_write")?;
        g.link(key, MeasuredBy, metric)?;
        for file in [
            "src/tranche.rs",
            "src/agent/context/calls/policy/tranche/award.rs",
            "source/src/native/duel/rules.rs",
            "source/src/change.rs",
            "src/lib.rs",
            "src/kernel.rs",
            "src/equivalence.rs",
        ] {
            g.link(key, CheckedBy, file)?;
        }
    }
    for (id, file) in [
        (2193, "proof/ledger/discovery.smt2"),
        (2194, "src/equivalence/discovery.rs"),
        (2195, "tests/capabilities/discovery_admission.rs"),
        (2196, "tests/original/discovery.rs"),
        (2197, "tests/original/discovery_policy.rs"),
        (2198, "source/src/advance/award/discovery.rs"),
        (2199, "source/src/advance/award/tests.rs"),
        (2200, "src/award/project.rs"),
    ] {
        g.add(
            id,
            file,
            Check,
            "WTN discovery admission and projection parity",
        )?;
        for key in [preview, ir, metric] {
            g.link(key, CheckedBy, file)?;
        }
    }
    for file in [
        "source/src/advance/award.rs",
        "source/src/advance/award/series.rs",
        "source/src/advance/award/choice.rs",
        "bridge/examples/review-cost.rs",
        "ci/review.sh",
        "perf/src/meter.rs",
    ] {
        g.link(metric, CheckedBy, file)?;
    }
    g.link(preview, CheckedBy, "tests/capabilities.rs")?;
    g.link(ir, CheckedBy, "tests/capabilities.rs")?;
    let pair = "reward.evidence_pair";
    let code = "reward.evidence_program";
    g.link("wtn", Offers, pair)?;
    g.link(preview, Offers, pair)?;
    g.link(pair, Offers, code)?;
    g.link(code, Uses, "compile")?;
    for (id, file) in [
        (2201, "src/equivalence/evidence_pair.rs"),
        (2202, "proof/ledger/evidence_pair.smt2"),
    ] {
        g.add(
            id,
            file,
            Check,
            "scope equality, report lineage and resolved operator overlap",
        )?;
    }
    for key in [pair, code] {
        g.link(key, Excludes, "retry_uncertain_write")?;
        for file in [
            "src/agent/context/calls/policy/tranche/award.rs",
            "src/award/project.rs",
            "src/equivalence.rs",
            "src/equivalence/discovery.rs",
            "src/equivalence/evidence_pair.rs",
            "proof/ledger/evidence_pair.smt2",
            "tests/capabilities.rs",
            "source/src/change.rs",
            "source/src/native/duel/rules.rs",
        ] {
            g.link(key, CheckedBy, file)?;
        }
    }
    let order = "reward.discovery_order";
    g.link("wtn", Offers, order)?;
    g.link(preview, Offers, order)?;
    g.link(order, Uses, ir)?;
    g.link(order, Excludes, "retry_uncertain_write")?;
    g.link(order, MeasuredBy, metric)?;
    let basis = "reward.discovery_basis";
    let replay = "reward.discovery_replay";
    g.link(order, Offers, basis)?;
    g.link(basis, Offers, replay)?;
    g.link(replay, Uses, order)?;
    for key in [basis, replay] {
        g.link("wtn", Offers, key)?;
        g.link(key, Uses, ir)?;
        g.link(key, Excludes, "retry_uncertain_write")?;
    }
    for (id, path) in [
        (2208, "src/award/index/schedule.rs"),
        (2209, "proof/ledger/discovery_schedule.smt2"),
        (2210, "tests/capabilities/discovery_schedule.rs"),
    ] {
        g.add(
            id,
            path,
            Check,
            "synthetic host order, scope equality, seen independent of hold",
        )?;
        for key in [basis, replay] {
            g.link(key, CheckedBy, path)?;
        }
    }
    for (i, path) in [
        (2203, "src/award/index.rs"),
        (2204, "proof/ledger/discovery_order.smt2"),
        (2205, "tests/capabilities/discovery_order.rs"),
        (2206, "source/src/advance/award/order.rs"),
    ] {
        g.add(
            i,
            path,
            Check,
            "WTN ordered discovery decisions, prior history membership and shared reserve",
        )?;
        for key in [order, metric, preview] {
            g.link(key, CheckedBy, path)?;
        }
        if i != 2206 {
            for key in [basis, replay] {
                g.link(key, CheckedBy, path)?;
            }
        }
    }
    for path in [
        "src/agent/context/calls/policy/tranche/award.rs",
        "src/award/project.rs",
        "proof/ledger/discovery.smt2",
        "tests/original/discovery.rs",
        "tests/original/discovery_policy.rs",
        "tests/capabilities.rs",
        "source/src/change.rs",
        "source/src/advance.rs",
        "source/src/native/duel/rules.rs",
        "source/src/advance/award.rs",
        "source/src/advance/award/discovery.rs",
        "source/src/advance/award/tests.rs",
        "source/src/advance/award/choice.rs",
        "source/src/advance/award/choice/tests.rs",
        "bridge/examples/review-cost.rs",
    ] {
        g.link(order, CheckedBy, path)?;
    }
    Ok(())
}
