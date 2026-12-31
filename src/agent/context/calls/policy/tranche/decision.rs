use super::*;
use crate::book::decision::TABLES;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let key = "ledger_decision";
    g.add(2000,key,Contract,"select read write route ledger hold veto replay cost proof exact measurement stamp paired time memory")?;
    for (name, _, _, _, host) in TABLES {
        g.link(host, MeasuredBy, key)?;
        let cost = format!("{name}_costs");
        g.link(&cost, Offers, key)?;
        g.link(key, Uses, &cost)?;
    }
    g.link(key, Offers, "session_decision")?;
    g.add(
        2207,
        "source/src/gate/binding.rs",
        Check,
        "graph plan run attempt observation bytes and reviewed verdict",
    )?;
    g.link(key, CheckedBy, "source/src/gate/binding.rs")?;
    g.link(key, CheckedBy, "source/src/record.rs")?;
    g.link("task_graph", Offers, key)?;
    for k in ["bounded_context", "host_authority", "verify_before_commit"] {
        g.link(key, Requires, k)?;
    }
    for k in ["implicit_write", "retry_uncertain_write"] {
        g.link(key, Excludes, k)?;
    }
    for (i, file) in (2001..).zip([
        "src/book/decision.rs",
        "source/src/native/duel/columns/samples/decision/ledger.rs",
        "source/src/native/duel/columns/samples/decision/ledger/binding.rs",
        "source/src/native/duel/columns/samples/decision/ledger/tests.rs",
        "proof/ledger/ledger_decision.smt2",
        "source/src/native/duel/columns/samples/tests.rs",
        "src/agent/context/calls/policy/tranche/decision.rs",
        "src/agent/context/calls/policy/tranche.rs",
        "source/src/gate_tests.rs",
        "src/book.rs",
    ]) {
        g.add(
            i,
            file,
            Check,
            "ledger candidate and matched evidence route",
        )?;
        g.link(key, CheckedBy, file)?;
    }
    for file in [
        "source/src/gate.rs",
        "source/src/native/duel/columns/samples/decision.rs",
        "source/src/native/duel/columns/samples.rs",
        "source/src/native/duel/choice.rs",
        "source/src/native/duel/phase.rs",
        "source/src/native/duel/phase/events/program.rs",
        "source/src/native/duel/rules.rs",
        "source/src/native/duel/links.rs",
        "source/src/query/api/native/snapshots.rs",
        "source/src/plan/work/request.rs",
        "tests/capabilities/phase/snapshot.rs",
        "src/agent/context/calls/capabilities/query/show/history/snapshot.rs",
    ] {
        g.link(key, CheckedBy, file)?;
    }
    Ok(())
}
