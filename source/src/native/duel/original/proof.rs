use super::{Command, Result, Value, check, hash, json, pipe, select};
use std::fmt::Write;

pub(in crate::native::duel) const MODEL: (&str, &[u8]) = (
    "proof/ledger/original.smt2",
    include_bytes!("../../../../../proof/ledger/original.smt2"),
);

pub(super) fn run(scope: &Value, solve: bool) -> Result<Value> {
    let mut script = std::str::from_utf8(MODEL.1)?.to_owned();
    let key = select(scope, &json!([null, 1, null]))?[2].clone();
    script.push_str("\n(assert (or\n");
    let mut tested = 0;
    let pair = json!([hash(b"wtn"), hash(b"trial")]);
    for bits in 0u8..32 {
        let [known, same, present, a, b] = [1, 2, 4, 8, 16].map(|m| bits & m != 0);
        let origin = if same {
            key.clone()
        } else {
            json!(hash(b"other"))
        };
        let mut candidate = pair.clone();
        if !a {
            candidate[0] = json!(hash(b"wrong_wtn"))
        }
        if !b {
            candidate[1] = json!(hash(b"wrong_trial"))
        }
        let prior = known.then(|| {
            json!([
                ["e".repeat(40), 9001, 1],
                99,
                hash(b"artifact"),
                origin,
                2,
                pair
            ])
        });
        for at in [1u64, 2, 3601, 3602, 3603, 9007199254740991] {
            let sample = json!([prior, at, present.then_some(&candidate)]);
            let claim = select(scope, &sample)?;
            check(claim[2] == key && claim[4] == false, "original_authority")?;
            writeln!(
                &mut script,
                "(distinct (reason {known} {same} 2 {at} {present} {a} {b}) {})",
                claim[3].as_u64().ok_or("original_code")?
            )?;
            tested += 1;
        }
    }
    script.push_str("))\n(check-sat)\n");
    let expected = [super::super::rules::TRACE, b"unsat\n"].concat();
    if solve {
        let actual = pipe::exchange(
            Command::new("z3").args(["-T:8", "-in", "-smt2"]),
            script.as_bytes(),
            128,
            "original_solver",
        )?;
        check(actual == expected, "original_trace")?;
    }
    Ok(json!([
        hash(MODEL.1),
        tested,
        hash(script.as_bytes()),
        hash(&expected)
    ]))
}
