pub(crate) const FILE: &str = "wtn-zyme/src/book/phase/sparse.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/phase_sparse.smt2",
    include_bytes!("../../../../../proof/ledger/phase_sparse.smt2"),
);

pub(in crate::native::duel) mod version;

pub(in crate::native) fn link(g: &mut crate::Graph) {
    if !g.data.files.contains(FILE) {
        return;
    }
    super::ranges::link(g);
    super::sweep::ingest::decimal::link(g);
    crate::advance::repeat::read::link(g);
    crate::advance::repeat::batch::link(g);
    let proof = format!("wtn-zyme/{}", PROOF.0);
    for id in [
        "wtn-zyme#phase_scan",
        "wtn-zyme#wtn_phase_snapshot",
        "wtn-zyme#commit_events",
        "wtn-zyme#wtn_commit_events",
        "wtn-zyme#event_commit_costs",
        "wtn-zyme#event_recovery",
    ] {
        for source in [
            FILE,
            "wtn-zyme/src/book/phase/render.rs",
            "wtn-zyme/bridge/src/native/matched/phase.rs",
            "wtn-zyme/bridge/src/native/matched/phase/sweep.rs",
            "deals/src/ledger_lookup.rs",
            "deals/src/ledger_settlement.rs",
        ] {
            g.data.link(id, "src", source);
        }
        g.data.link(id, "checked_by", &proof);
        g.data
            .link(id, "measured_by", "wtn-zyme/ci/ledger-pairs.sh");
        g.data.link(id, "uses", "wtn-zyme/bridge/sparse.toml");
        g.data.link(id, "test", "wtn-zyme/src/book/phase/tests.rs");
    }
    for id in [
        "wtn-zyme#commit_events",
        "wtn-zyme#wtn_commit_events",
        "wtn-zyme#event_commit_costs",
    ] {
        for file in [
            "wtn-zyme/bridge/src/native/matched/phase/events/tests.rs",
            "wtn-zyme/source/src/native/duel/phase/events/tests.rs",
        ] {
            g.data.link(id, "test", file);
        }
    }
}
