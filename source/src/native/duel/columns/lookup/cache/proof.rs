use super::{Result, Value, check, hash, json, pipe, select};
use std::{fmt::Write, process::Command};

pub(in crate::native::duel) const MODEL: (&str, &[u8]) = (
    "proof/ledger/scip.smt2",
    include_bytes!("../../../../../../../proof/ledger/scip.smt2"),
);

pub(super) fn run(scope: &Value, solve: bool) -> Result<Value> {
    let mut script = std::str::from_utf8(MODEL.1)?.to_string();
    let key = select(scope, &Value::Null)?;
    check(key[3] == 2 && key[4] == false, "index_empty")?;
    let mut count = 0;
    script.push_str("(assert (or\n");
    for matches in [true, false] {
        let origin = if matches {
            key[2].clone()
        } else {
            json!(hash(b"other"))
        };
        for same in [true, false] {
            let a = hash(b"index");
            let b = if same { a.clone() } else { hash(b"other") };
            for (used, now) in [
                (0, 1),
                (1, 0),
                (1, 1),
                (1, 3600),
                (1, 3601),
                (1, 3602),
                ((1u64 << 53) - 2, (1u64 << 53) - 1),
            ] {
                let d = select(scope, &json!([origin, used, now, a, b]))?;
                check(d[2] == key[2] && d[4] == false, "index_permission")?;
                writeln!(
                    script,
                    "(distinct (reason {matches} {same} {used} {now}) {})",
                    d[3].as_u64().ok_or("index_reason")?
                )?;
                count += 1;
            }
        }
    }
    script.push_str("))\n(check-sat)\n");
    let trace = [crate::native::duel::rules::TRACE, b"unsat\n"].concat();
    if solve {
        let actual = pipe::exchange(
            Command::new("z3").args(["-T:8", "-in", "-smt2"]),
            script.as_bytes(),
            128,
            "index_solver",
        )?;
        check(actual == trace, "index_model")?;
    }
    Ok(json!([
        hash(MODEL.1),
        count,
        hash(script.as_bytes()),
        hash(&trace)
    ]))
}
