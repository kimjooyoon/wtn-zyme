use super::{Result, Value, check, hash, json, pipe};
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

pub(super) fn prove() -> Result<()> {
    for (_, model) in MODELS {
        let result = pipe::exchange(
            Command::new("z3").args(["-T:8", "-in", "-smt2"]),
            model,
            256,
            "pair_solver",
        )?;
        check(result == TRACE, "pair_proof")?;
    }
    Ok(())
}

pub(super) fn proofs() -> Value {
    json!(MODELS.map(|(path, model)| (path, hash(model), hash(TRACE))))
}
