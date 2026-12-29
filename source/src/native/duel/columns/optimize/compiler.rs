use super::{Result, Value, check, hash};
use crate::{gate, replay};
use sha2::{Digest, Sha256};
use std::{
    io::{self, Read, Write},
    path::Path,
};
use wtn_zyme::Agent;

const LIMIT: usize = 8 << 20;

fn sizes(row: &Value) -> Result<[usize; 3]> {
    let sizes: [usize; 3] = serde_json::from_value(row[6].clone())?;
    check(
        sizes.iter().all(|x| (1..=LIMIT).contains(x)) && sizes[1] <= sizes[0],
        "opt_extent",
    )?;
    Ok(sizes)
}

pub(super) fn build(row: &Value, source: &[u8]) -> Result<Vec<u8>> {
    let [original, target, expected] = sizes(row)?;
    check(
        source.len() == original && row[7][0] == hash(source),
        "opt_input",
    )?;
    let indexed = match row[3].as_u64() {
        Some(0) if row[4].is_string() => false,
        Some(1) if row[4].is_null() => true,
        _ => return Err("opt_mode".into()),
    };
    let mut output = Vec::with_capacity(target);
    let mut digest = Sha256::new();
    let mut length = 0;
    let mut pages = 0;
    let body = source.strip_suffix(b"\n").ok_or("opt_lf")?;
    for line in body.split(|&x| x == 10) {
        check(
            (1..=262149).contains(&line.len()) && pages < 512,
            "opt_page",
        )?;
        let (n, rows): (u8, Value) = serde_json::from_slice(line)?;
        check(n == 71, "opt_op")?;
        let (step, code, reply) =
            Agent::compile_previews(&rows, indexed).map_err(|_| "opt_compile")?;
        length += reply.len() + 1;
        check(
            row[2] == step && length <= expected && output.len() + code.len() < target,
            "opt_budget",
        )?;
        digest.update(&reply);
        digest.update([10]);
        output.extend_from_slice(&code);
        output.push(10);
        pages += 1;
    }
    check(
        row[5][0] == pages
            && length == expected
            && output.len() == target
            && row[7][1] == hash(&output)
            && row[7][2] == hex::encode(digest.finalize()),
        "opt_match",
    )?;
    Ok(output)
}

fn budget(row: &Value, program: usize, reply: usize) -> Result<usize> {
    let [input, a, b] = sizes(row)?;
    check(a <= program && b <= reply, "opt_cap")?;
    Ok(input)
}

fn audit(bin: &Path, dir: &str, receipt: &str, source: &Value) -> Result<bool> {
    let read = |name: &str| {
        gate::read(
            Path::new(dir).join(name).to_str().ok_or("opt_path")?,
            8 << 20,
        )
    };
    let gate = read("gate.json")?;
    check(hash(&gate) == receipt, "opt_receipt")?;
    let expected: Value = serde_json::from_slice(&gate)?;
    let data = read("plan-observations.json")?;
    check(hash(&data) == expected["observations"], "opt_observation")?;
    let mut value: Value = serde_json::from_slice(&data)?;
    let columns = &mut value["ledger"]["raw"]["columns"];
    let a = columns.as_array_mut().ok_or("opt_columns")?;
    check(matches!(a.len(), 10..=13), "opt_schema")?;
    a.truncate(11);
    let prior = (a.len() == 11).then(|| a.pop().unwrap());
    let batch = super::super::program::build(bin)?;
    super::collect(&batch.cases, columns)?;
    check(
        prior.as_ref().is_none_or(|p| p == &columns[10]),
        "opt_changed",
    )?;
    let result = super::pages(columns)?;
    println!(
        "{}",
        crate::json!({"source":source,"replay":result[0],"previous_policy":prior.is_none(),
        "new_samples":0,"dispatch":false,"promote":false,"authority":[]})
    );
    Ok(true)
}

pub(in crate::native) fn emit(bin: &Path, args: &[String]) -> Result<bool> {
    let [dir, key, digest, platform, rest @ ..] = args else {
        return Err("opt_args".into());
    };
    let path = Path::new(dir).join("62.json");
    let mut g = replay::load(&path, key)?;
    gate::attach(&mut g, path.to_str().ok_or("opt_path")?, dir, digest, None)?;
    let ledger = g
        .ledger
        .as_ref()
        .and_then(Value::as_array)
        .ok_or("opt_ledger")?;
    check(
        ledger
            .first()
            .is_some_and(|r| r[0] == "source" && r[1][0] == *key && r[2] == *platform),
        "opt_platform",
    )?;
    if rest.is_empty() {
        return audit(bin, dir, digest, &ledger[0]);
    }
    let [id, ..] = rest else {
        return Err("opt_args".into());
    };
    let mut found = ledger
        .iter()
        .filter(|r| r[0] == "optimize" && r[1] == *id && id != "summary");
    let row = found.next().ok_or("opt_missing")?;
    check(found.next().is_none(), "opt_multiple")?;
    write(bin, row, rest)
}

pub(crate) fn write(bin: &Path, row: &Value, rest: &[String]) -> Result<bool> {
    let [id, code, reply, mode @ ..] = rest else {
        return Err("opt_args".into());
    };
    check(row[1] == *id, "opt_target")?;
    let n = budget(row, code.parse()?, reply.parse()?)?;
    let input = match mode {
        [] => {
            let mut raw = Vec::with_capacity(n);
            io::stdin()
                .lock()
                .take(n as u64 + 1)
                .read_to_end(&mut raw)?;
            raw
        }
        [m] if m == "1" => {
            let batch = super::super::program::build(bin)?;
            let mut case = batch
                .cases
                .into_iter()
                .find(|c| c.spec[0] == *id)
                .ok_or("opt_case")?;
            std::mem::take(&mut case.input[0])
        }
        _ => return Err("opt_args".into()),
    };
    let bytes = build(row, &input)?;
    io::stdout().lock().write_all(&bytes)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;
    #[test]
    fn output_is_bound_to_the_exact_source_step_answer_and_two_caps() -> Result<()> {
        let x = json!(["body_mode", [["2025-11-25", true], "read", "body"]]);
        let rows = json!([x, x]);
        for arm in [0, 1] {
            let (step, mut program, mut reply) = Agent::compile_previews(&rows, arm == 1).unwrap();
            let mut source = serde_json::to_vec(&(71, &rows))?;
            for buf in [&mut program, &mut reply, &mut source] {
                buf.push(10);
            }
            let a = program.len();
            let b = reply.len();
            let r = json!([
                "optimize",
                "test",
                step,
                arm,
                (arm == 0).then_some("unchanged"),
                [1, 2],
                [source.len(), a, b],
                [hash(&source), hash(&program), hash(&reply)],
                0
            ]);
            assert_eq!(budget(&r, a, b)?, source.len());
            assert!(budget(&r, a - 1, b).is_err() && budget(&r, a, b - 1).is_err());
            assert_eq!(build(&r, &source)?, program);
            assert!(build(&r, &source[..source.len() - 1]).is_err());
            for ptr in [
                "/2", "/3", "/5/0", "/6/0", "/6/1", "/6/2", "/7/0", "/7/1", "/7/2",
            ] {
                let mut bad = r.clone();
                *bad.pointer_mut(ptr).unwrap() = json!(0);
                if bad != r {
                    assert!(build(&bad, &source).is_err(), "{ptr}");
                }
            }
            source[2] = b'9';
            assert!(build(&r, &source).is_err());
        }
        Ok(())
    }
}
