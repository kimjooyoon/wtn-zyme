mod engine;
mod ledger;
mod pages;
mod wire;

use engine::Engine;
use ledger::{Prefixes, Scope};
use serde_json::{Value, json};
use std::{
    env,
    io::{self, BufRead, Write},
    process::ExitCode,
};
use wire::{Batch, Call};
use wtn_zyme::{Fault, compile};

const SPEC: &[u8] = include_bytes!("protocol.json");
type R<T> = Result<T, Fault>;

fn run<const TRACK: bool>(
    batch: Batch<'_>,
    out: &mut impl Write,
    live: bool,
) -> R<Vec<Vec<Value>>> {
    let mut spec: Value = serde_json::from_slice(SPEC).map_err(|_| (27, 0))?;
    let [fees, verdict]: [Vec<u8>; 2] =
        serde_json::from_value(spec["code"].take()).map_err(|_| (27, 0))?;
    let mut then: Value =
        serde_json::from_str(include_str!("../then.json")).map_err(|_| (27, 0))?;
    let predicate: Vec<u8> = serde_json::from_value(then["code"].take()).map_err(|_| (27, 0))?;
    let payment = compile(&fees)?;
    let classify = compile(&verdict)?;
    let select = compile(&predicate)?;
    let mut guard = select.kernel()?;
    let (scope, mut store) = Scope::load::<TRACK>(&batch)?;
    let (state, pin) = store.read_versioned().map_err(|_| (11, 0))?;
    if pin != batch.deals {
        return Err((31, 0));
    }
    let mut engine = Engine {
        ledger: &state.ledger,
        order: state.order()?,
        heads: Prefixes::build(&scope.input, &batch.limits)?,
        money: payment.kernel()?,
        classify: classify.kernel()?,
    };
    let mut last = 0;
    let mut retained = vec![None::<String>; batch.ops.len()];
    let mut room = if live { 1 << 18 } else { wire::OUTPUT };
    let mut records = Vec::new();
    for (i, (conditional, call)) in batch.ops.into_iter().enumerate() {
        let result = if guard.apply(&[conditional, last])?[0] == 0 {
            json!({"error":"previous_call_failed"})
        } else {
            match call {
                Call::Export(ids) => engine.export(&ids)?,
                Call::Check(data) => engine.verify(&data)?,
                Call::Absent => json!({"call":"handover REFERENCE","error":"no_argument"}),
                Call::Prior(j) => {
                    let answer = engine.verify(retained[j].as_deref().unwrap_or_default())?;
                    if batch.refs[j] == i {
                        retained[j] = None
                    }
                    answer
                }
            }
        };
        last = u64::from(engine::good(&result));
        let bytes = serde_json::to_vec(&result).map_err(|_| (27, i))?;
        room = room.checked_sub(bytes.len() + 1).ok_or((4, i))?;
        if live {
            pages::hold(&mut records, &result).map_err(|_| (4, i))?
        } else {
            out.write_all(&bytes)
                .and_then(|_| out.write_all(b"\n"))
                .map_err(|_| (21, i))?;
        }
        if batch.refs[i] > i
            && let Value::String(data) = result
        {
            retained[i] = Some(data)
        }
    }
    out.flush().map_err(|_| (21, 0))?;
    Ok(records)
}

fn execute(input: &mut impl BufRead, out: &mut impl Write, live: bool) -> R<()> {
    let mut header = [0u8; 4];
    input.read_exact(&mut header).map_err(|_| (27, 0))?;
    let len = u32::from_le_bytes(header) as usize;
    if len + 4 >= wire::MAX {
        return Err((4, 0));
    }
    let mut bytes = vec![0u8; len];
    input.read_exact(&mut bytes).map_err(|_| (27, 0))?;
    if !live && !input.fill_buf().map_err(|_| (27, 0))?.is_empty() {
        return Err((27, 0));
    }
    let batch = wire::decode(&bytes)?;
    if live && batch.ops.len() > 8 {
        return Err((4, 0));
    }
    let records = if batch.order {
        run::<true>(batch, out, live)?
    } else {
        run::<false>(batch, out, live)?
    };
    drop(bytes);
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
    let mut output = io::BufWriter::new(io::stdout().lock());
    match execute(&mut io::stdin().lock(), &mut output, live) {
        Ok(()) => ExitCode::SUCCESS,
        Err((e, i)) => {
            eprintln!("[-1,{e},{i}]");
            ExitCode::FAILURE
        }
    }
}
