use super::{Result, Value, hash, json, pipe};
use std::process::Command;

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

const TRACE: &[u8] = b"unsat\nunsat\nsat\nsat\nsat\n";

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

pub(super) fn prove() -> Result<()> {
    for (path, model) in MODELS.into_iter().chain([
        super::REVIEW_PROOF,
        super::GATHER_PROOF,
        super::FLIGHT_PROOF,
    ]) {
        let result = pipe::exchange(
            Command::new("z3").args(["-T:8", "-in", "-smt2"]),
            model,
            256,
            "pair_solver",
        )?;
        verify(path, &result)?;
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
