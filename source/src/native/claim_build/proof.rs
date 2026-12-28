use super::{Result, Value, check, hash, json, select};
use crate::native::pipe;
use std::{fmt::Write, process::Command};

pub(super) fn verify(solve: bool) -> Result<Value> {
    let model = include_str!("../../../../proof/ledger/claim_build.smt2");
    let mut script = model.to_owned();
    script.push_str("\n(assert (or\n");
    let mut n = 0;
    let scope = json!(["1".repeat(40), 10, 1, "arm64_linux", "a".repeat(64)]);
    let base = json!([
        scope,
        2,
        0,
        ["1".repeat(64), "2".repeat(64), "3".repeat(64)],
        0,
        80,
        0,
        "4".repeat(64)
    ]);
    for bits in 0..32 {
        let [same, seen, lib, fresh, collision] = [1, 2, 4, 8, 16].map(|i| bits & i != 0);
        let mut host = scope.clone();
        if !same {
            host[1] = json!(11)
        }
        for now in [1u64, 2, 3601, 3602, 3603, 9007199254740991] {
            let query = if seen {
                json!([
                    host,
                    now,
                    1,
                    [
                        if lib { "1" } else { "b" }.repeat(64),
                        if collision { "2" } else { "c" }.repeat(64),
                        "d".repeat(64)
                    ],
                    u8::from(fresh),
                    78,
                    71,
                    "e".repeat(64)
                ])
            } else {
                json!([host, now])
            };
            let reply = select(&base, &query)?;
            let code = reply[3].as_u64().ok_or("build_reason")?;
            check(
                reply[4] == seen && reply[5] == (seen && code == 0) && reply[6] == false,
                "build_credit",
            )?;
            writeln!(
                &mut script,
                "(distinct (reason {same} 2 {now} {seen} {lib} {fresh} {collision}) {code})"
            )?;
            n += 1;
        }
    }
    script.push_str("))\n(check-sat)\n");
    let expected = b"unsat\nunsat\nsat\nsat\nsat\nunsat\n";
    if solve {
        let bytes = pipe::exchange(
            Command::new("z3").args(["-T:8", "-in", "-smt2"]),
            script.as_bytes(),
            128,
            "build_solver",
        )?;
        check(bytes == expected, "build_model")?;
    }
    Ok(json!([
        hash(model.as_bytes()),
        n,
        hash(script.as_bytes()),
        hash(expected)
    ]))
}
