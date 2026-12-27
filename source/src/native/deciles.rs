use crate::{Result, Value};
use std::io::Write;
use std::process::Command;

const DECISION: &[u8] = include_bytes!("../plan/decision.smt2");
const BATCH: &[u8] = include_bytes!("../plan/batch.smt2");
const DECISION_RESULTS: &[u8] = b"unsat\nsat\nunsat\nsat\nunsat\nsat\nunsat\nunsat\n";
const BATCH_RESULTS: &[u8] = b"unsat\nunsat\nsat\nsat\nsat\n";

fn integer(gate: &Value, key: &str, default: Option<u64>) -> Result<u64> {
    match &gate[key] {
        Value::Null => default,
        value => value.as_u64(),
    }
    .ok_or_else(|| format!("deciles_integer/{key}").into())
}

fn model(gate: &Value) -> Result<Vec<u8>> {
    let n = integer(gate, "targets", None)?;
    let done = integer(gate, "done", None)?;
    let outside = integer(gate, "outside", None)?;
    let progress = integer(gate, "progress", None)?;
    let next = integer(gate, "next", Some(100))?;
    let needed = integer(gate, "needed", Some(0))?;
    let cuts = gate["thresholds"]
        .as_array()
        .filter(|v| v.len() == 10)
        .ok_or("deciles_thresholds")?;
    if n == 0
        || done > n
        || outside > done
        || needed > n
        || progress > 100
        || !progress.is_multiple_of(10)
        || !(10..=100).contains(&next)
        || !next.is_multiple_of(10)
    {
        return Err("deciles_range".into());
    }

    let mut bytes = DECISION.to_vec();
    writeln!(bytes, "(assert (= n {n}))\n(push)\n(assert (or")?;
    for (index, threshold) in cuts.iter().enumerate() {
        let i = index + 1;
        let cut = threshold.as_u64().ok_or("deciles_cut")?;
        if u128::from(cut) != (u128::from(n) * i as u128).div_ceil(10) {
            return Err("deciles_threshold".into());
        }
        writeln!(bytes, "(xor (>= done {cut}) (>= (* 10 done) (* {i} n)))")?;
        writeln!(bytes, "(xor (< rank {cut}) (< (* 10 rank) (* {i} n)))")?;
    }
    writeln!(bytes, "))\n(check-sat)\n(pop)")?;
    writeln!(bytes, "(assert (= done {done}))")?;
    writeln!(bytes, "(assert (= outside {outside}))")?;
    writeln!(bytes, "(assert (= demand (* n {})))", next / 10)?;
    writeln!(
        bytes,
        "(assert (or (not capacity) (not (= (- cut inside) {needed}))"
    )?;
    writeln!(
        bytes,
        "(not (= {progress} (* 10 (div (* inside 10) {n}))))))"
    )?;
    writeln!(bytes, "(check-sat)")?;
    Ok(bytes)
}

fn check(bytes: &[u8], expected: &[u8], label: &'static str) -> Result<()> {
    let out = super::run(Command::new("z3").args(["-T:5", "-in", "-smt2"]), bytes)?;
    if !out.status.success() || !out.stderr.is_empty() || out.stdout != expected {
        return Err(label.into());
    }
    Ok(())
}

pub(super) fn verify(gate: &Value) -> Result<()> {
    check(&model(gate)?, DECISION_RESULTS, "deciles_decision")?;
    check(BATCH, BATCH_RESULTS, "deciles_batch")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;

    fn partial() -> Value {
        json!({
            "targets":542, "thresholds":[55,109,163,217,271,326,380,434,488,542],
            "done":115, "outside":10, "progress":10, "next":20, "needed":4
        })
    }

    #[test]
    fn emits_two_queries_after_the_original_decision_model() -> Result<()> {
        let bytes = model(&partial())?;
        let suffix = std::str::from_utf8(bytes.strip_prefix(DECISION).unwrap())?;
        assert!(suffix.starts_with("(assert (= n 542))\n(push)\n(assert (or\n"));
        assert_eq!(suffix.matches("(xor (>= done ").count(), 10);
        assert_eq!(suffix.matches("(xor (< rank ").count(), 10);
        assert!(suffix.contains("(xor (>= done 109) (>= (* 10 done) (* 2 n)))\n"));
        assert!(suffix.contains("(xor (< rank 542) (< (* 10 rank) (* 10 n)))\n"));
        assert!(suffix.ends_with(concat!(
            "))\n(check-sat)\n(pop)\n",
            "(assert (= done 115))\n(assert (= outside 10))\n",
            "(assert (= demand (* n 2)))\n",
            "(assert (or (not capacity) (not (= (- cut inside) 4))\n",
            "(not (= 10 (* 10 (div (* inside 10) 542))))))\n(check-sat)\n"
        )));
        assert_eq!(suffix.matches("(check-sat)").count(), 2);
        Ok(())
    }

    #[test]
    fn completed_gate_uses_the_terminal_decile() -> Result<()> {
        let gate = json!({
            "targets":3, "thresholds":[1,1,1,2,2,2,3,3,3,3],
            "done":3, "outside":0, "progress":100, "next":null, "needed":null
        });
        let bytes = model(&gate)?;
        let suffix = std::str::from_utf8(bytes.strip_prefix(DECISION).unwrap())?;
        assert!(suffix.contains("(assert (= demand (* n 10)))\n"));
        assert!(suffix.contains("(not (= (- cut inside) 0))\n"));
        Ok(())
    }

    #[test]
    fn rejects_wrong_thresholds_types_and_vacuous_constraints() {
        for bad in [
            json!(108),
            json!(110),
            json!(109.0),
            json!("109"),
            Value::Null,
        ] {
            let mut gate = partial();
            gate["thresholds"][1] = bad;
            assert!(model(&gate).is_err());
        }
        for (key, bad) in [
            ("targets", json!(0)),
            ("targets", json!(542.0)),
            ("done", json!(543)),
            ("done", json!("1))\n(check-sat)")),
            ("outside", json!(-1)),
            ("outside", json!(116)),
            ("progress", Value::Null),
            ("progress", json!(10.0)),
            ("next", json!(false)),
            ("next", json!(0)),
            ("next", json!(15)),
            ("needed", json!(true)),
            ("needed", json!(0.5)),
            ("thresholds", json!([55, 109])),
        ] {
            let mut gate = partial();
            gate[key] = bad;
            assert!(model(&gate).is_err(), "{key}");
        }
    }
}
