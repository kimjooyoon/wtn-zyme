use super::{Case, Path, Result, Value, check, hash, program};
use crate::{gate, replay};
use std::io::{self, Read, Write};
use wtn_zyme::Agent;

const LIMIT: usize = 8 << 20;

pub(super) fn source(cases: &[Case]) -> Vec<u8> {
    cases
        .iter()
        .flat_map(|c| c.input[0].iter().copied())
        .collect()
}

fn parse(input: &[u8], count: usize) -> Result<Vec<Value>> {
    check(
        (1..=LIMIT).contains(&input.len()) && (1..=512).contains(&count),
        "group_extent",
    )?;
    let mut pages = Vec::with_capacity(count);
    for line in input
        .strip_suffix(b"\n")
        .ok_or("group_lf")?
        .split(|&c| c == 10)
    {
        check(
            pages.len() < count && (1..=262149).contains(&line.len()),
            "group_page",
        )?;
        let (op, rows): (u8, Value) = serde_json::from_slice(line)?;
        check(op == 71 && rows.is_array(), "group_op")?;
        pages.push(rows);
    }
    check(pages.len() == count, "group_pages")?;
    Ok(pages)
}

pub(super) fn build(input: &[u8], count: usize, joined: bool) -> Result<[Vec<u8>; 2]> {
    let pages = parse(input, count)?;
    if joined {
        let (mut code, mut reply) =
            Agent::compile_preview_group(&pages).map_err(|_| "group_compile")?;
        code.push(10);
        reply.push(10);
        return Ok([code, reply]);
    }
    let mut code = vec![];
    let mut reply = vec![];
    for rows in pages {
        let (_, a, b) = Agent::compile_previews(&rows, true).map_err(|_| "group_split")?;
        check(
            code.len() + a.len() < LIMIT && reply.len() + b.len() < LIMIT,
            "group_limit",
        )?;
        code.extend_from_slice(&a);
        code.push(10);
        reply.extend_from_slice(&b);
        reply.push(10);
    }
    Ok([code, reply])
}

fn sizes(row: &Value, cap: [usize; 2]) -> Result<[usize; 4]> {
    let [count, n, a, b]: [usize; 4] = serde_json::from_value(row[3].clone())?;
    check(
        (1..=512).contains(&count)
            && [n, a, b].iter().all(|v| (1..=LIMIT).contains(v))
            && a <= cap[0]
            && b <= cap[1]
            && (row[2] == 0 || row[2] == 118),
        "group_caps",
    )?;
    Ok([count, n, a, b])
}

pub(super) fn verified(row: &Value, input: &[u8], cap: [usize; 2]) -> Result<[Vec<u8>; 2]> {
    let [count, n, a, b] = sizes(row, cap)?;
    check(input.len() == n && row[4][0] == hash(input), "group_input")?;
    let [bytes, reply] = build(input, count, row[2] == 118)?;
    check(
        bytes.len() == a
            && reply.len() == b
            && row[4][1] == hash(&bytes)
            && row[4][2] == hash(&reply),
        "group_output",
    )?;
    Ok([bytes, reply])
}

pub(in crate::native) fn emit(bin: &Path, args: &[String]) -> Result<bool> {
    let [
        dir,
        key,
        digest,
        platform,
        family,
        program,
        reply,
        mode @ ..,
    ] = args
    else {
        return Err("group_args".into());
    };
    let path = Path::new(dir).join("62.json");
    let mut g = replay::load(&path, key)?;
    gate::attach(
        &mut g,
        path.to_str().ok_or("group_path")?,
        dir,
        digest,
        None,
    )?;
    let rows = g
        .ledger
        .as_ref()
        .and_then(Value::as_array)
        .ok_or("group_ledger")?;
    check(
        rows.first()
            .is_some_and(|r| r[0] == "source" && r[1][0] == *key && r[2] == *platform),
        "group_platform",
    )?;
    let mut it = rows
        .iter()
        .filter(|r| r[0] == "preview_group" && r[1] == *family && r[2].is_u64());
    let row = it.next().ok_or("group_missing")?;
    check(it.next().is_none(), "group_duplicate")?;
    let selection = matches!(mode, [m] if m == "2" || m == "3");
    if selection {
        super::session::evidence(rows, row)?;
    }
    let row = row.clone();
    drop(g);
    let row = &row;
    let caps = [program.parse()?, reply.parse()?];
    let n = sizes(row, caps)?[1];
    let input = match mode {
        [] => {
            let mut v = Vec::with_capacity(n);
            io::stdin().lock().take(n as u64 + 1).read_to_end(&mut v)?;
            v
        }
        [m] if m == "2" => {
            let mut bytes = vec![0; n];
            io::stdin().lock().read_exact(&mut bytes)?;
            bytes
        }
        [m] if m == "1" || m == "3" => {
            let batch = program::build(bin)?;
            let cases = batch
                .cases
                .as_chunks::<10>()
                .0
                .iter()
                .find(|c| super::family(&c[0].spec) == Some(family.as_str()))
                .ok_or("group_case")?;
            source(cases)
        }
        _ => return Err("group_mode".into()),
    };
    let [out, answer] = verified(row, &input, caps)?;
    if selection {
        let stamp = super::session::stamp([key, digest, platform], row)?;
        drop(input);
        drop(out);
        super::session::serve(
            &stamp,
            row,
            &answer,
            io::stdin().lock(),
            io::stdout().lock(),
        )?;
    } else {
        io::stdout().lock().write_all(&out)?;
    }
    Ok(true)
}
