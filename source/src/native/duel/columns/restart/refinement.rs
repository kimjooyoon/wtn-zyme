use super::{PROOF, Reopened, Result, Value, check, hash, json};
use crate::native::pipe;
use std::{fmt::Write, process::Command};
use wtn_zyme::Agent;

fn read(row: &Value) -> Result<Value> {
    let frame = serde_json::to_vec(&json!([71, [[row["op"], row["args"]]]]))?;
    let bytes = Agent::stream_bundle(&frame).ok_or("restart_frame")?;
    let mut out: Value = serde_json::from_slice(&bytes)?;
    check(
        out[0] == 71
            && out[1] == 1
            && out[2][0][0]["dispatch"] == false
            && out[2][0][0]["authority"] == "none",
        "restart_reply",
    )?;
    Ok(out[2][0][0]["preview"].take())
}

fn number(v: &Value) -> Result<usize> {
    v.as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .ok_or("restart_number".into())
}

fn assertion(
    output: &mut String,
    input: &Value,
    reply: &Value,
    mid: usize,
    end: usize,
) -> Result<()> {
    let args = &input["args"];
    let f = number(&args[0][1])?;
    let count = format!("(count-at {f} {mid} {end})");
    match input["op"].as_str() {
        Some("crash_reply") => {
            let id = number(&args[1][1])?;
            let retry = reply[2].as_bool().ok_or("restart_retry")?;
            let found = match reply[0].as_str() {
                Some("recorded") if reply[1].is_string() => true,
                Some("hold") if reply[1].is_null() => false,
                _ => return Err("restart_result".into()),
            };
            writeln!(output, "(or {retry} (distinct {found} (<= {id} {count})))")?;
        }
        Some("crash_group") => {
            let staged = reply[1].as_array().ok_or("restart_offsets")?.len();
            let bytes = hex::decode(reply[0].as_str().ok_or("restart_bytes")?)?.len();
            let head = mid - 14;
            let total = end - 40;
            writeln!(
                output,
                "(or (distinct {staged} {count}) (distinct {bytes} (ite (< {f} {mid}) 0 (ite (< {f} {end}) {head} {total}))))"
            )?;
        }
        _ => return Err("restart_op".into()),
    }
    Ok(())
}

pub(super) fn prove(inputs: &[Value], data: &Reopened) -> Result<Value> {
    let mid = data.prefix + 6 + 8;
    let end = data.image.len() + 4 * 6 + 2 * 8;
    let mut smt = std::str::from_utf8(PROOF.1)?.to_string();
    smt.push_str("\n(assert (or\n");
    let mut table = vec![[false; 5]; end + 1];
    for j in inputs {
        let args = &j["args"];
        let k = match j["op"].as_str() {
            Some("crash_group") => 0,
            Some("crash_reply") if j["want"][0] != "quarantine" => {
                let id = number(&args[1][1])?;
                if !(1..=4).contains(&id) || args[1][0] != (1 + usize::from(id > 1)) {
                    continue;
                }
                id
            }
            _ => continue,
        };
        let offset = number(&args[0][1])?;
        check(
            args[0][0] == end && offset <= end && !table[offset][k],
            "restart_repeated_cut",
        )?;
        table[offset][k] = true;
        assertion(&mut smt, j, &read(j)?, mid, end)?;
    }
    check(table.iter().flatten().all(|b| *b), "restart_missing_cut")?;
    smt.push_str("))\n(check-sat)\n");
    let trace = pipe::exchange(
        Command::new("z3").args(["-T:8", "-in", "-smt2"]),
        smt.as_bytes(),
        256,
        "restart_solver",
    )?;
    check(
        trace == b"unsat\nunsat\nsat\nsat\nsat\nunsat\n",
        "restart_refinement",
    )?;
    Ok(json!([
        table.len(),
        table.len() * 5,
        hash(smt.as_bytes()),
        hash(&trace)
    ]))
}

#[test]
fn retries_partial_images_and_early_receipts_are_counterexamples() -> Result<()> {
    let mut q = std::str::from_utf8(PROOF.1)?.to_owned();
    for (offset, op, out) in [
        (52, "crash_reply", json!(["recorded", "aa", true])),
        (51, "crash_reply", json!(["recorded", "aa", false])),
        (52, "crash_reply", json!(["hold", null, false])),
        (51, "crash_group", json!(["00", [[1, 1], [2, 2]]])),
        (
            52,
            "crash_group",
            json!(["00", [[1, 1], [2, 2], [3, 3], [4, 4]]]),
        ),
    ] {
        q.push_str("(push)\n(assert ");
        assertion(
            &mut q,
            &json!({"op":op,"args":[[52,offset],[2,4]]}),
            &out,
            18,
            52,
        )?;
        q.push_str(")\n(check-sat)\n(pop)\n");
    }
    let trace = pipe::exchange(
        Command::new("z3").args(["-T:8", "-in", "-smt2"]),
        q.as_bytes(),
        256,
        "restart_solver_control",
    )?;
    assert_eq!(
        trace,
        b"unsat\nunsat\nsat\nsat\nsat\nsat\nsat\nsat\nsat\nsat\n"
    );
    Ok(())
}
