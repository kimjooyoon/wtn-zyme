#[path = "../settlement/engine.rs"]
mod engine;
mod ledger;
#[path = "../settlement/pages.rs"]
mod pages;
mod wire;

use ledger::{Index, Scope};
use serde_json::{Value, json};
use std::{
    env,
    io::{self, BufRead, Write},
    process::ExitCode,
};
use wire::{Call, Permit, Plan, Step};
use wtn_zyme::{Fault, compile};

const SPEC: &[u8] = include_bytes!("../settlement/protocol.json");
const CONTRACT: &[u8] = include_bytes!("protocol.json");
type R<T> = Result<T, Fault>;

fn cost(batch: &wire::Batch<'_>, finished: usize, steps: &[(u64, Step<'_>)]) -> R<()> {
    let mut sizes = Vec::<usize>::new();
    let mut total = steps
        .iter()
        .map(|(_, step)| match step {
            Step::Read("balance", _) => 64 * 4096,
            _ => 4096,
        })
        .sum::<usize>();
    for (i, (_, call)) in batch.ops.iter().enumerate() {
        let count = match call {
            Call::Export(names) if names.is_empty() => finished,
            Call::Export(names) => names.len(),
            Call::Check(data) => {
                if data.len() > 65536 || data.lines().any(|s| s.len() > 1024) {
                    return Err((4, i));
                }
                total += data.len() * 6;
                let amount = wire::header(wire::records(data).next().unwrap_or_default())
                    .map_or(0, |h| finished.min(h.finished as usize));
                wire::records(data).count() + amount
            }
            Call::Prior(j) => sizes[*j],
            Call::Absent => 0,
        };
        if count > 2048 {
            return Err((4, i));
        }
        sizes.push(count);
        total += count * 4096;
        if total > wire::OUTPUT {
            return Err((4, i));
        }
    }
    Ok(())
}

fn close_name(
    ledger: &deals::Ledger,
    to: Option<&str>,
    line: &str,
    parts: &[String; 4],
) -> Option<Value> {
    let who = to?;
    if ledger.knows(who) {
        return None;
    }
    let other = ledger.like(who)?;
    let [a, b, c, d] = parts;
    Some(lines::fault(&format!(
        "{who}{a}{other}{b}{who}{c}{line}{d}"
    )))
}

fn run<const TRACK: bool>(plan: Plan<'_>, out: &mut impl Write, live: bool) -> R<Vec<Vec<Value>>> {
    let Plan {
        mut bank,
        steps,
        growth,
        writes,
    } = plan;
    let mut spec: Value = serde_json::from_slice(SPEC).map_err(|_| (27, 0))?;
    let [fees, verdict]: [Vec<u8>; 2] =
        serde_json::from_value(spec["code"].take()).map_err(|_| (27, 0))?;
    let mut then: Value =
        serde_json::from_str(include_str!("../then.json")).map_err(|_| (27, 0))?;
    let predicate: Vec<u8> = serde_json::from_value(then["code"].take()).map_err(|_| (27, 0))?;
    let parts: Vec<Vec<u8>> = serde_json::from_value(then["near"].take()).map_err(|_| (27, 0))?;
    let near: [String; 4] = parts
        .into_iter()
        .map(String::from_utf8)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| (27, 0))?
        .try_into()
        .map_err(|_| (27, 0))?;
    let prices = compile(&fees)?;
    let classify = compile(&verdict)?;
    let predicate = compile(&predicate)?;
    let mut select = predicate.kernel()?;
    if !env::current_dir()
        .ok()
        .and_then(|p| {
            p.file_name()?
                .to_str()
                .map(|x| x.starts_with("zyme-settle-chain-"))
        })
        .unwrap_or(false)
    {
        return Err((18, 0));
    }
    let (scope, mut store) = Scope::load::<TRACK>(&bank)?;
    let (state, mut pin) = store.read_versioned().map_err(|_| (11, 0))?;
    if pin != bank.deals {
        return Err((31, 0));
    }
    cost(&bank, state.order()?.len() + writes, &steps)?;
    let mut index = Index::start(&scope.input, std::mem::take(&mut bank.limits), growth)?;
    scope.stamp(index.heads.end)?;
    let mut saved = vec![None::<String>; bank.ops.len()];
    let mut records = Vec::new();
    let mut previous = 0;
    let mut remaining = wire::OUTPUT;
    let mut receipt = Vec::new();
    for (i, (conditional, step)) in steps.into_iter().enumerate() {
        let value = if select.apply(&[conditional, previous])?[0] == 0 {
            json!({"error":"previous_call_failed"})
        } else {
            match step {
                Step::Receipt(k) => {
                    let state = store.read().map_err(|_| (11, i))?;
                    let mut engine = engine::Engine {
                        ledger: &state.ledger,
                        order: state.order()?,
                        heads: index.heads,
                        money: prices.kernel()?,
                        classify: classify.kernel()?,
                    };
                    let result = match &bank.ops[k].1 {
                        Call::Export(names) => engine.export(names)?,
                        Call::Check(kept) => engine.verify(kept)?,
                        Call::Prior(j) => {
                            let result = engine.verify(saved[*j].as_deref().unwrap_or_default())?;
                            if bank.refs[*j] == k {
                                saved[*j] = None
                            }
                            result
                        }
                        Call::Absent => json!({"call":"handover REFERENCE","error":"no_argument"}),
                    };
                    index.heads = engine.heads;
                    if bank.refs[k] > k
                        && let Some(s) = result.as_str()
                    {
                        index.retain();
                        saved[k] = Some(s.to_owned());
                    }
                    result
                }
                Step::Read(name, arg) => {
                    match ledger::History::<TRACK>::VIEW.data(&mut store, name, arg) {
                        Ok(line) => serde_json::from_str(&line).map_err(|_| (27, i))?,
                        Err(reason) => lines::fault(&reason),
                    }
                }
                Step::Write(line, to) => {
                    let doc = store.read().map_err(|_| (11, i))?;
                    if let Some(reason) = close_name(&doc.ledger, to, &line, &near) {
                        reason
                    } else {
                        scope.stamp(index.heads.end)?;
                        scope.input.unlock().map_err(|_| (11, i))?;
                        let append = store.add_at(&line, &pin);
                        scope.input.lock_shared().map_err(|_| (21, i))?;
                        let result = match append {
                            Ok(new) => {
                                index.advance(&line).map_err(|_| (21, i))?;
                                pin = new;
                                json!({"added":1})
                            }
                            Err(error) if error.starts_with("ledger_changed:") => {
                                return Err((31, i));
                            }
                            Err(error)
                                if error.is_empty()
                                    || error.contains("written but")
                                    || error.contains("revision uncertain")
                                    || error.contains("market.deals:") =>
                            {
                                return Err((21, i));
                            }
                            Err(error) => lines::fault(&error),
                        };
                        scope.stamp(index.heads.end).map_err(|_| (21, i))?;
                        if store.read_versioned().map_err(|_| (21, i))?.1 != pin {
                            return Err((21, i));
                        }
                        result
                    }
                }
            }
        };
        previous = u64::from(engine::good(&value));
        receipt.clear();
        serde_json::to_writer(&mut receipt, &value).map_err(|_| (21, i))?;
        receipt.push(b'\n');
        remaining = remaining.checked_sub(receipt.len()).ok_or((4, i))?;
        if live {
            if pages::hold(&mut records, &value).is_err() {
                records.push(
                    receipt
                        .chunks(1024)
                        .enumerate()
                        .map(|(k, x)| json!([k, lines::to_hex(x)]))
                        .collect(),
                )
            }
        } else {
            out.write_all(&receipt).map_err(|_| (21, i))?;
        }
    }
    if index.scanned != index.heads.end {
        return Err((21, 0));
    }
    scope.stamp(index.heads.end)?;
    out.flush().map_err(|_| (21, 0))?;
    Ok(records)
}

fn execute(input: &mut impl BufRead, out: &mut impl Write, permit: Permit) -> R<()> {
    let mut raw = [0; 4];
    input.read_exact(&mut raw).map_err(|_| (27, 0))?;
    let len = u32::from_le_bytes(raw) as usize;
    if len + 4 >= wire::MAX {
        return Err((4, 0));
    }
    let mut bytes = vec![0; len];
    input.read_exact(&mut bytes).map_err(|_| (27, 0))?;
    let live = permit.live;
    if !live && !input.fill_buf().map_err(|_| (27, 0))?.is_empty() {
        return Err((27, 0));
    }
    let plan = wire::program(&bytes, permit)?;
    let records = if plan.bank.order {
        run::<true>(plan, out, live)?
    } else {
        run::<false>(plan, out, live)?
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
    let Some(permit) = Permit::parse(&args) else {
        return ExitCode::from(12);
    };
    let mut out = io::BufWriter::new(io::stdout().lock());
    match execute(&mut io::stdin().lock(), &mut out, permit) {
        Ok(()) => ExitCode::SUCCESS,
        Err((e, i)) => {
            eprintln!("[-1,{e},{i}]");
            ExitCode::FAILURE
        }
    }
}
