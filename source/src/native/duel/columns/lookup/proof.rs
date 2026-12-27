use super::{Data, PROOF, Result, Value, check, hash, json, number};
use crate::native::pipe;
use std::{collections::BTreeSet, fmt::Write, process::Command};
use wtn_zyme::Agent;

pub(super) fn execute(op: &str, args: &Value) -> Result<Value> {
    let frame = serde_json::to_vec(&json!([71, [[op, args]]]))?;
    let reply = Agent::stream_bundle(&frame).ok_or("lookup_execute")?;
    let mut result: Value = serde_json::from_slice(&reply)?;
    let preview = result[2][0][0]["preview"].take();
    check(
        result == json!([71,1,[[{"authority":"none","dispatch":false,"preview":null}]]]),
        "lookup_result",
    )?;
    Ok(preview)
}

fn hits(query: &mut String, mask: usize, anchors: usize, set: [bool; 4]) -> Result<()> {
    let [candidate, formal, stale, survives] = set;
    writeln!(
        query,
        "(let ((h (hits (_ bv{mask} 5) (_ bv{anchors} 5)))) (or (distinct h {candidate}) (distinct h {formal}) (distinct h {stale}) (= h {survives})))"
    )?;
    Ok(())
}

fn solve(q: &str) -> Result<Vec<u8>> {
    pipe::exchange(
        Command::new("z3").args(["-T:8", "-in", "-smt2"]),
        q.as_bytes(),
        256,
        "lookup_solver",
    )
}

pub(super) fn run(jobs: &[Value], data: &Data) -> Result<Value> {
    let mut observed: [Vec<Value>; 3] = Default::default();
    for j in jobs.iter().filter(|j| j["valid"] == true) {
        let op = j["op"].as_str().ok_or("lookup_job")?;
        let Some(k) = ["fd_cut", "fd_peers", "fd_evidence"]
            .iter()
            .position(|name| *name == op)
        else {
            continue;
        };
        let reply = execute(op, &j["args"])?;
        check(reply == j["want"], "lookup_output")?;
        observed[k].push(reply);
    }
    check(
        observed.iter().all(|v| v.len() == data.affected.len()),
        "lookup_rows",
    )?;
    let mut script = std::str::from_utf8(PROOF.1)?.to_owned();
    script.push_str("\n(assert (or\n");
    let mut count = 0;
    for (m, expected) in data.affected.iter().enumerate() {
        let set = |v: &Value| -> Result<BTreeSet<usize>> { Ok(serde_json::from_value(v.clone())?) };
        let candidate = set(&observed[0][m]["roots"])?;
        let formal = set(expected)?;
        let stale = set(&observed[1][m]["affected"])?;
        let survived = set(&observed[2][m])?;
        check(candidate == formal, "lookup_cut")?;
        for (i, t) in data.nodes.iter().enumerate() {
            let id = 100 + i;
            let anchor = number(&t[1])?;
            check((1..=31).contains(&anchor), "lookup_anchor")?;
            hits(
                &mut script,
                m,
                anchor,
                [
                    candidate.contains(&id),
                    formal.contains(&id),
                    stale.contains(&id),
                    survived.contains(&id),
                ],
            )?;
            count += 1;
        }
    }
    script.push_str("))\n(check-sat)\n");
    let trace = solve(&script)?;
    check(
        trace == b"unsat\nunsat\nsat\nsat\nsat\nunsat\n",
        "lookup_refinement",
    )?;
    Ok(json!([
        data.affected.len(),
        count,
        hash(script.as_bytes()),
        hash(&trace)
    ]))
}

#[test]
fn missed_anchors_extra_clients_stale_reuse_and_reference_drift_have_witnesses() -> Result<()> {
    let mut q = std::str::from_utf8(PROOF.1)?.to_owned();
    for mode in 0..4 {
        let mut v = [true, true, true, false];
        v[mode] = !v[mode];
        q.push_str("(push)\n(assert ");
        hits(&mut q, 16, 17, v)?;
        q.push_str(")\n(check-sat)\n(pop)\n");
    }
    q.push_str("(assert ");
    hits(&mut q, 2, 17, [true, false, false, true])?;
    q.push_str(")\n(check-sat)\n");
    assert_eq!(
        solve(&q)?,
        b"unsat\nunsat\nsat\nsat\nsat\nsat\nsat\nsat\nsat\nsat\n"
    );
    Ok(())
}
