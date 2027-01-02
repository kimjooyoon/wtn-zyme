use super::*;
mod origins;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let program = "checkpoint.program";
    let review = crate::cutover::STEPS[0].key;
    g.link("wtn", Offers, review)?;
    g.link(program, Offers, review)?;
    g.link(review, Excludes, "retry_uncertain_write")?;
    for (id, path) in [
        (2305, "src/cutover/images.rs"),
        (2306, "proof/ledger/cutover_images.smt2"),
    ] {
        g.add(
            id,
            path,
            Check,
            "nine-image handover binding, no runtime authority",
        )?;
        g.link(review, CheckedBy, path)?;
    }
    let handover = crate::cutover::STEPS[1].key;
    g.add(
        2262,
        "proof/ledger/handover.smt2",
        Check,
        "report window and review routing only",
    )?;
    g.link(handover, CheckedBy, "proof/ledger/handover.smt2")?;
    g.add(
        2263,
        "tests/capabilities/handover.rs",
        Check,
        "genesis handover report and fresh read only",
    )?;
    g.link("wtn", Offers, handover)?;
    g.link(review, Offers, handover)?;
    g.link(handover, CheckedBy, "proof/ledger/cutover_images.smt2")?;
    g.link(handover, CheckedBy, "src/cutover/images.rs")?;
    g.link(handover, Uses, "checkpoint.observe")?;
    g.link(handover, Excludes, "retry_uncertain_write")?;
    let custody = crate::cutover::STEPS[2].key;
    for (id, path) in [
        (2264, "src/cutover/custody.rs"),
        (2265, "tests/capabilities/custody.rs"),
        (2266, "proof/ledger/custody.smt2"),
        (2267, "src/cutover/custody/prompt.rs"),
        (2268, "tests/capabilities/custody/prompt.rs"),
        (2269, "src/cutover/custody/evidence.rs"),
        (2273, "source/src/custody.rs"),
        (2274, "proof/ledger/custody_quorum.smt2"),
        (2275, "source/src/custody/tests.rs"),
        (2276, "tests/capabilities/custody/fixture.rs"),
        (2277, "src/cutover/custody/evidence/appointments.rs"),
        (2278, "proof/ledger/custody_appointments.smt2"),
        (2279, "source/src/custody/appointments.rs"),
        (2303, "src/cutover/custody/evidence/opening.rs"),
        (2304, "proof/ledger/custody_opening.smt2"),
    ] {
        g.add(id, path, Check, "pinned opening report, no authority")?;
        g.link(custody, CheckedBy, path)?;
    }
    g.link(handover, CheckedBy, "tests/capabilities/custody/fixture.rs")?;
    g.link("wtn", Offers, custody)?;
    g.link(handover, Offers, custody)?;
    g.link(custody, CheckedBy, "tests/capabilities/handover.rs")?;
    g.link(custody, Uses, "checkpoint.observe")?;
    g.link(custody, Excludes, "retry_uncertain_write")?;
    let rekey = crate::cutover::STEPS[3].key;
    let cases = "tests/capabilities/rekey.rs";
    g.add(2307, cases, Check, "pinned replacement discovery only")?;
    g.link("wtn", Offers, rekey)?;
    g.link(review, Offers, rekey)?;
    g.link(rekey, Uses, "checkpoint.floor")?;
    g.link(rekey, Uses, "checkpoint.observe")?;
    g.link(rekey, CheckedBy, cases)?;
    g.link(rekey, Excludes, "retry_uncertain_write")?;
    let succession = crate::cutover::STEPS[4].key;
    g.link("wtn", Offers, succession)?;
    g.link(review, Offers, succession)?;
    g.link(succession, Uses, "checkpoint.floor")?;
    g.link(succession, Uses, "checkpoint.observe")?;
    g.link(succession, Excludes, "retry_uncertain_write")?;
    for (id, path) in [
        (2308, "src/cutover/succession.rs"),
        (2309, "tests/capabilities/succession.rs"),
        (2310, "proof/succession/Read.lean"),
    ] {
        g.add(id, path, Check, "pinned read prefix only")?;
        g.link(succession, CheckedBy, path)?;
    }
    let blood = crate::blood::STEPS[0].key;
    g.link(succession, Uses, blood)?;
    g.link(program, Offers, blood)?;
    for (id, path) in [
        (2333, "examples/blood/main.rs"),
        (2334, "examples/blood/catalog.rs"),
        (2335, "ci/blood/guard.sh"),
        (2336, "ci/blood/check.sh"),
        (2337, "ci/blood/tools.sh"),
        (2338, "examples/blood/tests.rs"),
        (2339, "examples/blood/price.rs"),
        (2340, "examples/blood/evidence.rs"),
        (2341, "ci/blood/coverage"),
        (2348, "examples/blood/snapshot.rs"),
        (2349, "src/blood/lookup.rs"),
        (2350, "src/blood/table.rs"),
        (2351, "src/agent/packed/tables.rs"),
        (2352, "proof/induction/price/run.sh"),
        (2353, "proof/induction/price/runner.rs"),
        (2354, "proof/induction/bytes/runner.rs"),
        (2355, "examples/blood/edits.rs"),
        (2356, "proof/ledger/Instances.lean"),
        (2357, "examples/evidence/ledger.rs"),
        (2358, "proof/ledger/Check.lean"),
    ] {
        g.add(
            id,
            path,
            Check,
            "project proof inputs and BloodLean receipts",
        )?;
        g.link(blood, CheckedBy, path)?;
    }
    g.link("exact_ledger", CheckedBy, "proof/ledger/Instances.lean")?;
    g.link("exact_ledger", CheckedBy, "examples/evidence/ledger.rs")?;
    let cost = "checkpoint_costs";
    g.add(
        2233,
        cost,
        Contract,
        "wtn-zyme-source 12 11 floor [sha256] WTN checkpoint time heap compiler_object image_parts executable drift wtn lowered folded",
    )?;
    let [floor_ir, floor, trace] = crate::floor::STEPS else {
        return Err((31, 0));
    };
    g.link(program, Offers, floor_ir.key)?;
    g.link(floor_ir.key, Offers, floor.key)?;
    g.link(floor.key, Offers, trace.key)?;
    g.link(trace.key, Uses, floor_ir.key)?;
    g.link(floor_ir.key, Uses, "compile")?;
    g.link(floor.key, MeasuredBy, cost)?;
    let ordered = "checkpoint.trace_cost";
    g.add(2342,ordered,Contract,"pq_floor_ir 3 WTN fallback ordered trace folded consecutive compiled rebuilt paired starts no promotion")?;
    g.link(trace.key, MeasuredBy, ordered)?;
    g.link(ordered, Uses, blood)?;
    g.link(ordered, Uses, floor_ir.key)?;
    g.link(ordered, Excludes, "retry_uncertain_write")?;
    for (id, path) in [
        (2343, "proof/floortrace/Serial.lean"),
        (2344, "tests/original/trace.rs"),
        (2345, "tests/capabilities/floor_trace.rs"),
        (2346, "examples/blood/ordered.rs"),
        (2347, "examples/blood/selection.rs"),
        (2359, "proof/floortrace/Program.lean"),
        (2360, "src/floor/program.rs"),
    ] {
        g.add(
            id,
            path,
            Check,
            "same locked trace and stop on uncertain write",
        )?;
        g.link(ordered, CheckedBy, path)?;
        g.link(trace.key, CheckedBy, path)?;
    }
    for path in [
        "proof/ledger/check.sh",
        "ci/blood/check.sh",
        "ci/blood/tools.sh",
        "examples/blood/main.rs",
        "proof/ledger/floor.smt2",
    ] {
        g.link(ordered, CheckedBy, path)?;
    }
    let candidate = "checkpoint_folded";
    g.add(
        2292,
        candidate,
        Rule,
        "checkpoint::folded 64 bit relative clock successor status lookup generated from plan SMT equivalence only no authority",
    )?;
    g.link(cost, Uses, candidate)?;
    for (id, path) in [
        (2293, "src/equivalence/folded.rs"),
        (2294, "src/checkpoint/folded.rs"),
    ] {
        g.add(id, path, Check, "folded conditional projection")?;
        g.link(candidate, CheckedBy, path)?;
        g.link(cost, CheckedBy, path)?;
        for step in crate::checkpoint::STEPS.iter().chain(crate::floor::STEPS) {
            g.link(step.key, CheckedBy, path)?;
        }
    }
    for path in [
        "proof/ledger/checkpoint.smt2",
        "proof/ledger/floor.smt2",
        "tests/capabilities/floor.rs",
        "tests/capabilities/checkpoint.rs",
        "source/src/advance/award/choice.rs",
        "bridge/examples/review-cost.rs",
    ] {
        g.link(candidate, CheckedBy, path)?;
    }
    let times = "ledger_ci_costs";
    g.add(
        2287,
        times,
        Contract,
        "wtn-zyme-source 13 108 queue stdin queue.jsonl 178 ledger.duel 13 68 179 ledger.review 180 ledger.forecast ms outside children peak RSS",
    )?;
    g.link("queue", MeasuredBy, times)?;
    for (id, path) in [
        (2288, "ci/queue.sh"),
        (2289, "source/src/native/cost/queue.rs"),
        (2290, "source/src/native/cost/queue/tests.rs"),
    ] {
        g.add(id, path, Check, "ordered cost observations")?;
        g.link(times, CheckedBy, path)?;
    }
    for path in [
        "ci/source.sh",
        "ci/observe.sh",
        "ci/review.sh",
        "ci/ledger-pairs.sh",
        "source/src/query/api/native.rs",
    ] {
        g.link(times, CheckedBy, path)?;
    }
    g.add(
        2291,
        "bridge/sparse.toml",
        Check,
        "single review codegen unit",
    )?;
    for key in [
        cost,
        "review_projection_costs",
        "discovery_projection_costs",
    ] {
        g.link(times, Uses, key)?;
        g.link(key, CheckedBy, "bridge/sparse.toml")?;
    }
    for (id, path) in [
        (2283, "src/equivalence/floor.rs"),
        (2284, "src/floor/generated.rs"),
        (2285, "tests/original/floor.rs"),
        (2286, "tests/original/floor_rule.rs"),
    ] {
        g.add(id, path, Check, "WTN locked checkpoint compare")?;
        g.link(cost, CheckedBy, path)?;
        for s in crate::floor::STEPS {
            g.link(s.key, CheckedBy, path)?;
        }
    }
    for (id, path) in [
        (2234, "src/checkpoint/generated.rs"),
        (2235, "src/equivalence/checkpoint.rs"),
        (2236, "tests/original/checkpoint.rs"),
        (2237, "src/agent/context/calls/policy/tranche/checkpoint.rs"),
        (2238, "source/src/relations/projection.rs"),
        (2239, "source/src/advance/award/checkpoint.rs"),
        (2240, "source/src/advance/report.rs"),
    ] {
        g.add(id, path, Check, "checkpoint arithmetic comparison")?;
        g.link(cost, CheckedBy, path)?;
        for s in crate::checkpoint::STEPS {
            g.link(s.key, CheckedBy, path)?;
        }
    }
    for (id, path) in [
        (2243, "source/src/advance/image.rs"),
        (2244, "source/src/advance/image/tests.rs"),
    ] {
        g.add(
            id,
            path,
            Check,
            "ARM64 ELF Mach-O compiler_object and final image independently required",
        )?;
        for ledger in [
            cost,
            "review_projection_costs",
            "discovery_projection_costs",
        ] {
            g.link(ledger, CheckedBy, path)?;
        }
    }
    for path in [
        "src/tranche.rs",
        "src/agent/context/calls/policy/tranche/checkpoint.rs",
        "tests/capabilities.rs",
        "source/src/native/duel/rules.rs",
        "proof/ledger/checkpoint.smt2",
        "src/checkpoint.rs",
        "tests/original/checkpoint.rs",
    ] {
        g.link(handover, CheckedBy, path)?;
        g.link(custody, CheckedBy, path)?;
    }
    for k in [review, handover, custody] {
        g.link(k, CheckedBy, "source/tests/mcp_release.rs")?;
    }
    g.link(review, CheckedBy, "source/src/query/api/native.rs")?;
    g.link(handover, CheckedBy, "tests/capabilities/handover.rs")?;
    g.link(program, Uses, "compile")?;
    for key in [
        review,
        handover,
        custody,
        floor_ir.key,
        floor.key,
        trace.key,
    ] {
        g.link(key, CheckedBy, "source/src/relations/projection.rs")?;
        g.link(key, CheckedBy, "source/src/change.rs")?;
    }
    for s in crate::floor::STEPS {
        g.link("wtn", Offers, s.key)?;
        g.link(s.key, Excludes, "retry_uncertain_write")?;
        for path in [
            "tests/original/checkpoint.rs",
            "tests/capabilities/checkpoint.rs",
            "src/agent/context/calls/policy/tranche/checkpoint.rs",
            "src/checkpoint.rs",
            "src/equivalence/checkpoint.rs",
            "src/equivalence/discovery.rs",
            "src/tranche.rs",
            "src/lib.rs",
            "src/equivalence.rs",
            "tests/capabilities.rs",
            "source/src/native/duel/rules.rs",
            "source/src/advance/award/checkpoint.rs",
            "source/src/advance/award/choice.rs",
            "bridge/examples/review-cost.rs",
        ] {
            g.link(s.key, CheckedBy, path)?;
        }
    }
    for path in [
        "src/tranche.rs",
        "src/lib.rs",
        "src/agent/context/calls/policy/tranche/checkpoint.rs",
        "src/checkpoint.rs",
        "src/checkpoint/generated.rs",
        "src/equivalence/checkpoint.rs",
        "source/src/custody.rs",
        "source/src/native/duel/rules.rs",
        "src/cutover/custody/evidence.rs",
        "tests/capabilities/custody/fixture.rs",
        "tests/capabilities.rs",
    ] {
        g.link(review, CheckedBy, path)?;
    }
    for s in crate::checkpoint::STEPS {
        g.link("wtn", Offers, s.key)?;
        if s.key != program {
            g.link(program, Offers, s.key)?;
            g.link(s.key, MeasuredBy, cost)?;
        }
        g.link(s.key, Excludes, "retry_uncertain_write")?;
        for path in [
            "src/tranche.rs",
            "src/lib.rs",
            "src/agent/context/calls/policy/tranche.rs",
            "src/equivalence.rs",
            "src/equivalence/discovery.rs",
            "tests/capabilities.rs",
            "source/src/change.rs",
            "source/src/native/duel/rules.rs",
        ] {
            g.link(s.key, CheckedBy, path)?;
        }
    }
    for path in [
        "src/floor.rs",
        "source/src/native/duel/original.rs",
        "proof/ledger/floor.smt2",
        "tests/capabilities/floor.rs",
        "ci/review.sh",
        "bridge/examples/review-cost.rs",
        "source/src/advance/award.rs",
        "source/src/advance/award/choice.rs",
        "source/src/advance/award/choice/tests.rs",
        "source/src/advance/award/tests.rs",
        "source/src/advance/award/series.rs",
        "src/checkpoint.rs",
        "proof/ledger/checkpoint.smt2",
        "tests/capabilities/checkpoint.rs",
        "perf/src/meter.rs",
    ] {
        g.link(cost, CheckedBy, path)?;
    }
    origins::attach(g, trace.key, ordered)
}
