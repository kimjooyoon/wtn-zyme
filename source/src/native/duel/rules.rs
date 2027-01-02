use super::*;
use std::process::Command;

pub(crate) const OPTIONAL_PROOFS: [(&str, (&str, &[u8])); 92] = [
    (
        "wtn-zyme/src/cutover/images.rs",
        (
            "proof/ledger/cutover_images.smt2",
            include_bytes!("../../../../proof/ledger/cutover_images.smt2"),
        ),
    ),
    (
        "wtn-zyme/src/cutover/custody/evidence/opening.rs",
        (
            "proof/ledger/custody_opening.smt2",
            include_bytes!("../../../../proof/ledger/custody_opening.smt2"),
        ),
    ),
    (
        "wtn-zyme/src/cutover/custody/evidence/appointments.rs",
        (
            "proof/ledger/custody_appointments.smt2",
            include_bytes!("../../../../proof/ledger/custody_appointments.smt2"),
        ),
    ),
    (
        "wtn-zyme/src/cutover/custody/evidence.rs",
        (
            "proof/ledger/custody_quorum.smt2",
            include_bytes!("../../../../proof/ledger/custody_quorum.smt2"),
        ),
    ),
    (
        "wtn-zyme/tests/capabilities/custody.rs",
        (
            "proof/ledger/custody.smt2",
            include_bytes!("../../../../proof/ledger/custody.smt2"),
        ),
    ),
    (
        "wtn-zyme/tests/capabilities/handover.rs",
        (
            "proof/ledger/handover.smt2",
            include_bytes!("../../../../proof/ledger/handover.smt2"),
        ),
    ),
    (
        "wtn-zyme/src/floor.rs",
        (
            "proof/ledger/floor.smt2",
            include_bytes!("../../../../proof/ledger/floor.smt2"),
        ),
    ),
    (
        "wtn-zyme/src/checkpoint.rs",
        (
            "proof/ledger/checkpoint.smt2",
            include_bytes!("../../../../proof/ledger/checkpoint.smt2"),
        ),
    ),
    (
        "wtn-zyme/src/award/index/schedule.rs",
        (
            "proof/ledger/discovery_schedule.smt2",
            include_bytes!("../../../../proof/ledger/discovery_schedule.smt2"),
        ),
    ),
    (
        "wtn-zyme/src/award/index.rs",
        (
            "proof/ledger/discovery_order.smt2",
            include_bytes!("../../../../proof/ledger/discovery_order.smt2"),
        ),
    ),
    (
        "wtn-zyme/src/equivalence/evidence_pair.rs",
        (
            "proof/ledger/evidence_pair.smt2",
            include_bytes!("../../../../proof/ledger/evidence_pair.smt2"),
        ),
    ),
    (
        "wtn-zyme/src/equivalence/discovery.rs",
        (
            "proof/ledger/discovery.smt2",
            include_bytes!("../../../../proof/ledger/discovery.smt2"),
        ),
    ),
    (
        "wtn-zyme/src/award.rs",
        (
            "proof/ledger/award.smt2",
            include_bytes!("../../../../proof/ledger/award.smt2"),
        ),
    ),
    (
        phase::events::sequence::order::OBSERVE,
        (
            "proof/ledger/observed_order.smt2",
            include_bytes!("../../../../proof/ledger/observed_order.smt2"),
        ),
    ),
    (
        phase::events::sequence::isolation::FILE,
        (
            "proof/ledger/series_meter.smt2",
            include_bytes!("../../../../proof/ledger/series_meter.smt2"),
        ),
    ),
    (
        "wtn-zyme/src/book/fused/history/sequence/order.rs",
        (
            "proof/ledger/commit_order.smt2",
            include_bytes!("../../../../proof/ledger/commit_order.smt2"),
        ),
    ),
    (
        "wtn-zyme/src/book/fused/history/reconcile/page.rs",
        (
            "proof/ledger/forecast_replies.smt2",
            include_bytes!("../../../../proof/ledger/forecast_replies.smt2"),
        ),
    ),
    (
        "wtn-zyme/src/book/fused/history/sequence.rs",
        (
            "proof/ledger/forecast_chain.smt2",
            include_bytes!("../../../../proof/ledger/forecast_chain.smt2"),
        ),
    ),
    (
        "wtn-zyme/src/book/fused/history/reconcile.rs",
        (
            "proof/ledger/forecast_reconcile.smt2",
            include_bytes!("../../../../proof/ledger/forecast_reconcile.smt2"),
        ),
    ),
    (
        "wtn-zyme/src/book/effects/forecast.rs",
        (
            "proof/ledger/commit_forecast.smt2",
            include_bytes!("../../../../proof/ledger/commit_forecast.smt2"),
        ),
    ),
    (
        "wtn-zyme/src/book/effects/stage.rs",
        (
            "proof/ledger/commit_stage.smt2",
            include_bytes!("../../../../proof/ledger/commit_stage.smt2"),
        ),
    ),
    (
        "wtn-zyme/src/book/effects.rs",
        (
            "proof/ledger/commit_effects.smt2",
            include_bytes!("../../../../proof/ledger/commit_effects.smt2"),
        ),
    ),
    (
        crate::advance::repeat::batch::FILE,
        crate::advance::repeat::batch::PROOF,
    ),
    (
        phase::sweep::ingest::decimal::FILE,
        phase::sweep::ingest::decimal::PROOF,
    ),
    (
        crate::advance::repeat::read::FILE,
        crate::advance::repeat::read::PROOF,
    ),
    (phase::ranges::FILE, phase::ranges::PROOF),
    (phase::sparse::FILE, phase::sparse::PROOF),
    (crate::plan::admission::FILE, crate::plan::admission::PROOF),
    (
        crate::advance::repeat::strata::FILE,
        crate::advance::repeat::strata::PROOF,
    ),
    (
        crate::advance::repeat::execute::FILE,
        crate::advance::repeat::execute::PROOF,
    ),
    (
        crate::advance::repeat::limits::FILE,
        crate::advance::repeat::limits::PROOF,
    ),
    (crate::advance::repeat::FILE, crate::advance::repeat::PROOF),
    (cover::FILE, cover::PROOF),
    (
        columns::group::projection::FILE,
        columns::group::projection::PROOF,
    ),
    (restore::FILE, restore::PROOF),
    (
        columns::samples::decision::ledger::FILE,
        columns::samples::decision::ledger::PROOF,
    ),
    (
        columns::samples::decision::FILE,
        columns::samples::decision::PROOF,
    ),
    (
        phase::events::snapshot::session::FILE,
        phase::events::snapshot::session::PROOF,
    ),
    (
        phase::events::snapshot::stage::FILE,
        phase::events::snapshot::stage::PROOF,
    ),
    (
        phase::events::snapshot::FILE,
        phase::events::snapshot::PROOF,
    ),
    (phase::source::FILE, phase::source::PROOF),
    (phase::sweep::refresh::FILE, phase::sweep::refresh::PROOF),
    (phase::sweep::ingest::FILE, phase::sweep::ingest::PROOF),
    (phase::events::matrix::FILE, phase::events::matrix::PROOF),
    (phase::matrix::FILE, phase::matrix::PROOF),
    (phase::sweep::patch::FILE, phase::sweep::patch::PROOF),
    (phase::sweep::minimize::FILE, phase::sweep::minimize::PROOF),
    (phase::events::program::FILE, phase::events::program::PROOF),
    (phase::sweep::lowering::FILE, phase::sweep::lowering::PROOF),
    (phase::sweep::cursor::FILE, phase::sweep::cursor::PROOF),
    (phase::sweep::program::FILE, phase::sweep::program::PROOF),
    (history::resume::FILE, history::resume::PROOF),
    (history::join::FILE, history::join::PROOF),
    (history::scope::FILE, history::scope::PROOF),
    (phase::events::windows::FILE, phase::events::windows::PROOF),
    (phase::sweep::batch::FILE, phase::sweep::batch::PROOF),
    (original::FILE, original::MODEL),
    (crate::change::FILE, crate::change::MODEL),
    (REVIEW_FILE, REVIEW_PROOF),
    (GATHER_FILE, GATHER_PROOF),
    (FLIGHT_FILE, FLIGHT_PROOF),
    (CLOSE_FILE, CLOSE_PROOF),
    (SCALE_FILE, scale::PROOF),
    (SCATTER_FILE, scatter::PROOF),
    (TABLE_FILE, review::tickets::PROOF),
    (fused::FILE, fused::PROOF),
    (EPOCH_FILE, epochs::PROOF),
    (phase::FILE, phase::PROOF),
    (phase::commit::FILE, phase::commit::PROOF),
    (phase::events::FILE, phase::events::PROOF),
    (recovery::FILE, recovery::PROOF),
    (phase::layout::FILE, phase::layout::PROOF),
    (phase::pack::FILE, phase::pack::PROOF),
    (phase::wire::FILE, phase::wire::PROOF),
    (phase::reduce::FILE, phase::reduce::PROOF),
    (phase::sweep::FILE, phase::sweep::PROOF),
    (phase::sweep::WINDOW, phase::sweep::MODEL),
    (columns::delta::FILE, columns::delta::PROOF),
    (columns::optimize::FILE, columns::optimize::PROOF),
    (columns::group::FILE, columns::group::PROOF),
    (columns::group::window::FILE, columns::group::window::PROOF),
    (history::FILE, history::PROOF),
    (history::PICK_FILE, history::PICK_PROOF),
    (columns::FILE, columns::PROOF),
    (columns::ACCESS_FILE, columns::ACCESS_PROOF),
    (columns::resident::FILE, columns::resident::PROOF),
    (columns::heap::FILE, columns::heap::PROOF),
    (columns::bindings::FILE, columns::bindings::PROOF),
    (columns::schedule::FILE, columns::schedule::PROOF),
    (columns::restart::FILE, columns::restart::PROOF),
    (columns::lookup::FILE, columns::lookup::PROOF),
    (columns::lookup::cache::FILE, columns::lookup::cache::MODEL),
];

pub(super) const MODELS: [(&str, &[u8]); 3] = [
    (
        "proof/ledger/ordering.smt2",
        include_bytes!("../../../../proof/ledger/ordering.smt2"),
    ),
    (
        "proof/ledger/transition.smt2",
        include_bytes!("../../../../proof/ledger/transition.smt2"),
    ),
    (
        "proof/ledger/choice.smt2",
        include_bytes!("../../../../proof/ledger/choice.smt2"),
    ),
];

pub(super) const TRACE: &[u8] = b"unsat\nunsat\nsat\nsat\nsat\n";

fn verify(path: &str, result: &[u8]) -> Result<()> {
    if result == TRACE {
        return Ok(());
    }
    let mut actual = result.split_inclusive(|&c| c == b'\n');
    let mut index = 1;
    for expected in TRACE.split_inclusive(|&c| c == b'\n') {
        let next = actual.next().unwrap_or_default();
        if next != expected {
            let reason = match next {
                b"sat\n" => "sat",
                b"unsat\n" => "unsat",
                b"timeout\n" => "timeout",
                b"unknown\n" => "unknown",
                b"" => "missing",
                _ => "invalid",
            };
            return Err(format!("pair_proof/{path}/{index}/{reason}").into());
        }
        index += 1;
    }
    Err(format!("pair_proof/{path}/{index}/extra").into())
}

pub(super) fn prove_model((path, model): (&str, &[u8])) -> Result<()> {
    let timeout = if path == "proof/ledger/checkpoint.smt2" {
        "-T:30"
    } else {
        "-T:8"
    };
    let result = pipe::exchange(
        Command::new("z3").args([timeout, "-in", "-smt2"]),
        model,
        256,
        "pair_solver",
    )?;
    verify(path, &result)
}

pub(super) fn prove() -> Result<()> {
    for proof in MODELS.into_iter().chain(OPTIONAL_PROOFS.map(|(_, p)| p)) {
        prove_model(proof)?;
    }
    Ok(())
}

pub(super) fn proofs() -> Value {
    json!(MODELS.map(|(path, model)| (path, hash(model), hash(TRACE))))
}

#[test]
fn exact_trace_or_first_different_verdict() {
    assert!(verify("p", TRACE).is_ok());
    for (bytes, reason) in [
        (&b"timeout\n"[..], "1/timeout"),
        (b"unsat\ntimeout\n", "2/timeout"),
        (b"unsat\nsat\n", "2/sat"),
        (b"unsat\nunsat\n", "3/missing"),
        (b"unsat\nunsat\nunsat\n", "3/unsat"),
        (b"unsat\nunsat\nsat\nunknown\n", "4/unknown"),
        (b"unsat\nunsat\nsat\nsat\nsat", "5/invalid"),
        (b"unsat\nunsat\nsat\nsat\nsat\nsat\n", "6/extra"),
    ] {
        assert_eq!(
            verify("p", bytes).unwrap_err().to_string(),
            format!("pair_proof/p/{reason}")
        );
    }
}
