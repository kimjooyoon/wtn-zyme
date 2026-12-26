mod codec;
mod index;
mod pages {
    include!("../settlement/pages.rs");

    pub fn retain(records: &mut Vec<Vec<Value>>, mut value: Value, bytes: &[u8]) {
        let rows = if let Value::Array(items) = value {
            items
        } else if let Some(held) = value.get_mut("held") {
            let Value::Array(items) = held.take() else {
                unreachable!()
            };
            value.as_object_mut().unwrap().remove("held");
            let mut rows = vec![value];
            rows.extend(items);
            rows
        } else if value.is_string() {
            vec![value]
        } else {
            if hold(records, &value).is_ok() {
                return;
            }
            Vec::new()
        };
        if rows.iter().all(|entry| charge(entry) <= 3760) && (!rows.is_empty() || bytes == b"[]\n")
        {
            records.push(rows)
        } else {
            records.push(
                bytes
                    .chunks(1024)
                    .enumerate()
                    .map(|(k, x)| json!([k, lines::to_hex(x)]))
                    .collect(),
            )
        }
    }
}
mod stream;
use wtn_zyme::Fault;
type R<T> = Result<T, Fault>;
const SPEC: &[u8] = include_bytes!("protocol.json");
mod files;

#[allow(dead_code)]
mod phases {
    include!("../src/bin/phase_stream.rs");

    pub fn encode(
        op: u8,
        ids: &[&str],
        day: u64,
        kernel: &mut Kernel<'_>,
        mut label: impl FnMut(&str) -> Label,
    ) -> Result<Value, ()> {
        if ids.is_empty()
            || ids.len() > POSITIONS
            || ids.iter().map(|s| s.len() + 1).sum::<usize>() > LIMIT + 1
        {
            return Err(());
        }
        let mode = [10, 11, 13][(op - 7) as usize];
        let mut row = Row::default();
        for name in ids {
            row.add(kernel, label(name), 1, mode != 10)?
        }
        row.finish(mode, day)
    }
}

use codec::{Ask, NAMES, Program};
use deals::Ledger;
use serde_json::{Value, json};
use std::{
    env,
    io::{self, BufRead, Write},
    process::ExitCode,
};
use stream::State;
use wtn_zyme::{Kernel, compile};

enum View<'a> {
    Sparse(&'a State),
    Full(&'a Ledger),
}

impl View<'_> {
    fn answer(&self, query: &Ask<'_>, phase: &mut Kernel<'_>, refusal: &Value) -> R<Value> {
        let op = query.op;
        let name = NAMES[op as usize];
        let key = query.args.first().copied().unwrap_or_default();
        if op == 6 && !key.is_empty() {
            return Ok(json!({"error":"takes_no_argument","name":name}));
        }
        if op >= 7 {
            let value = match self {
                Self::Sparse(s) => phases::encode(op, &query.args, s.day, phase, |id| {
                    s.find(id).map(|c| c.phase_name())
                }),
                Self::Full(d) => phases::encode(op, &query.args, d.day, phase, d.phase_labels()),
            };
            return Ok(value.unwrap_or_else(|_| refusal.clone()));
        }
        if key.is_empty() && !matches!(op, 0 | 4 | 6) {
            return Ok(json!({"error":"no_argument","name":name}));
        }
        if op == 2 {
            let claim = match self {
                Self::Sparse(s) => s.find(key).map(|c| json!(c.answer(key, Some(s.day)))),
                Self::Full(d) => d.find(key).map(|c| json!(c.answer(key, Some(d.day)))),
            };
            return Ok(claim.unwrap_or_else(|| json!({"error":"no_claim","name":key})));
        }
        match self {
            Self::Sparse(s) => Ok(s.answer(query)),
            Self::Full(d) if op == 6 => Ok(json!({"day":d.day,"counts":d.phase_totals()})),
            Self::Full(d) => {
                let q = deals::TOOL
                    .questions
                    .iter()
                    .find(|q| q.name == name)
                    .ok_or((26, 0))?;
                Ok((q.answer)(d, &query.args.join(" ")).unwrap_or_else(|e| lines::fault(&e)))
            }
        }
    }
}

fn run(program: Program<'_>, live: bool, out: &mut impl Write) -> R<Vec<Vec<Value>>> {
    let err = |_| (27, 0);
    let mut contract: Value = serde_json::from_slice(SPEC).map_err(err)?;
    let code: Vec<u8> = serde_json::from_value(contract["code"].take()).map_err(err)?;
    let mut grouping: Value =
        serde_json::from_str(include_str!("../phase_stream.json")).map_err(err)?;
    let grouped: Vec<u8> = serde_json::from_value(grouping["code"].take()).map_err(err)?;
    let fail: Vec<u8> = serde_json::from_value(grouping["fault"].take()).map_err(err)?;
    let refusal = serde_json::from_slice(&fail).map_err(err)?;
    let accounting = compile(&code)?;
    let plans = compile(&grouped)?;
    let mut groups = plans.kernel()?;
    let mut scope = files::Scope::load()?;
    let state = scope.project(&program, &mut accounting.kernel()?)?;
    let mut store;
    let view = match state.as_ref() {
        Some(s) => View::Sparse(s),
        None => {
            store = lines::Store::<Ledger>::with_keys("market.deals", "keys".into());
            let (d, revision) = store.read_versioned().map_err(|_| (11, 0))?;
            if revision != program.deals {
                return Err((31, 0));
            }
            View::Full(d)
        }
    };
    let mut records = Vec::new();
    let mut room = if live { 1 << 22 } else { codec::MAX };
    let mut bytes = Vec::new();
    for (i, q) in program.calls.iter().enumerate() {
        let v = view.answer(q, &mut groups, &refusal)?;
        bytes.clear();
        serde_json::to_writer(&mut bytes, &v).map_err(err)?;
        bytes.push(b'\n');
        room = room.checked_sub(bytes.len()).ok_or((4, i))?;
        if live {
            pages::retain(&mut records, v, &bytes)
        } else {
            out.write_all(&bytes).map_err(|_| (21, i))?
        }
    }
    out.flush().map_err(|_| (21, 0))?;
    Ok(records)
}

fn execute(input: &mut impl BufRead, out: &mut impl Write, live: bool) -> R<()> {
    let mut length = [0; 4];
    input.read_exact(&mut length).map_err(|_| (27, 0))?;
    let n = u32::from_le_bytes(length) as usize;
    if n + 4 >= codec::LIMIT {
        return Err((4, 0));
    }
    let mut data = vec![0; n];
    input.read_exact(&mut data).map_err(|_| (27, 0))?;
    if !live && !input.fill_buf().map_err(|_| (27, 0))?.is_empty() {
        return Err((27, 0));
    }
    let records = run(codec::unpack(&data)?, live, out)?;
    drop(data);
    if live {
        pages::choose(input, out, records).map_err(|_| (27, 0))?
    }
    Ok(())
}

fn main() -> ExitCode {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args == ["52"] {
        return pages::serve();
    }
    let live = args == ["3", "52"];
    if !live && args != ["3"] {
        return ExitCode::from(12);
    }
    let mut out = io::BufWriter::new(io::stdout().lock());
    match execute(&mut io::stdin().lock(), &mut out, live) {
        Ok(()) => ExitCode::SUCCESS,
        Err((e, i)) => {
            eprintln!("[-1,{e},{i}]");
            ExitCode::FAILURE
        }
    }
}
