use deals::{Ledger, Phase, Place, TOOL};
use lines::Store;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Read as Input, Write},
    os::unix::fs::OpenOptionsExt,
    process::ExitCode,
};
use wtn_zyme::{Agent, Fault, compile};

const LIMIT: usize = 1 << 24;
const MAX: usize = 65536;
const QUERIES: [&str; 10] = [
    "audit", "balance", "claim", "offers", "usage", "fund", "read", "rules", "settled", "funds",
];
type Block = ([u8; 32], Value, Value);
type Ask = (usize, Vec<Vec<u8>>);
type Step = (u8, u8, u16);
type Batch = (u8, Vec<u8>, Vec<Block>, Vec<Ask>, Vec<Step>);

fn render(blocks: Vec<Block>) -> Result<Vec<String>, Fault> {
    let mut agent = Agent::certified()?;
    let mut actions = Vec::new();
    let mut remaining = LIMIT;
    for (i, (pin, src, args)) in blocks.into_iter().enumerate() {
        let mut emitted = agent.request(&json!([46, lines::to_hex(&pin), src, args]))?;
        let raw: Vec<u8> = serde_json::from_value(emitted[1].take()).map_err(|_| (27, i))?;
        remaining = remaining.checked_sub(raw.len()).ok_or((4, i))?;
        let text = String::from_utf8(raw).map_err(|_| (27, i))?;
        if !text.ends_with('\n') {
            return Err((27, i));
        }
        let origin = actions.len();
        actions.extend(text.lines().map(str::to_owned));
        if actions.len() > MAX
            || actions.len() - origin != emitted[2].as_array().ok_or((27, i))?.len()
        {
            return Err((4, i));
        }
    }
    Ok(actions)
}

fn read_args((op, words): Ask) -> Result<(&'static str, String), Fault> {
    let valid = match op {
        0 => words.is_empty(),
        1 | 5 => (1..=2).contains(&words.len()),
        2 | 4 | 6 | 7 => words.len() == 1,
        3 => words.len() <= 2,
        8 => words.len() <= 64,
        9 => words.len() <= 1,
        _ => false,
    };
    if !valid {
        return Err((26, op));
    }
    let mut argument = String::new();
    for word in words {
        let token = std::str::from_utf8(&word).map_err(|_| (27, op))?;
        if token.is_empty() || lines::events::name(token, 500).is_err() {
            return Err((27, op));
        }
        if !argument.is_empty() {
            argument.push(' ')
        }
        argument.push_str(token);
    }
    Ok((QUERIES[op], argument))
}

fn amount(d: &Ledger, who: &str) -> u64 {
    d.purse(&Place::Person(who.into())).sum()
}

fn submit(
    store: &mut Store<Ledger>,
    line: &str,
    fragments: &[String; 4],
) -> Result<String, String> {
    let mut parts = line.split_ascii_whitespace();
    let op = parts.next().unwrap_or_default();
    let check = match op {
        "deposit" | "grant" => parts.next(),
        "pay" => parts.nth(1),
        "offer" => parts.nth(3),
        _ => None,
    };
    if let Some(person) = check {
        let doc = store.read()?;
        if !doc.knows(person)
            && let Some(other) = doc.like(person)
        {
            let [a, b, c, d] = fragments;
            return Err(format!("{person}{a}{other}{b}{person}{c}{line}{d}"));
        }
    }
    if !matches!(op, "clear" | "refute") {
        return store
            .add(line)
            .map(|count| json!({"added":count}).to_string());
    }
    let id = parts.next().unwrap_or_default();
    let judge = parts.next().unwrap_or_default();
    let doc = store.read()?;
    let Some(claim) = doc.find(id) else {
        return store
            .add(line)
            .map(|count| json!({"added":count}).to_string());
    };
    let prior: BTreeMap<_, _> = [judge, &claim.payer, &claim.by, &claim.disputed_by]
        .into_iter()
        .map(|k| (k, amount(doc, k)))
        .collect();
    let count = store.add(line)?;
    let doc = store.read()?;
    let mut gets = BTreeMap::new();
    for (who, initial) in prior {
        if let Some(n) = amount(doc, who).checked_sub(initial).filter(|v| *v > 0) {
            gets.insert(who, n);
        }
    }
    let outcome = match doc.find(id).map(|c| c.phase) {
        Some(Phase::Refuted) => "not_paid",
        Some(Phase::Disputed) => "another_judge",
        _ => "paid_later",
    };
    Ok(json!({"added":count,"by":claim.by,"gets":gets,"claim":outcome}).to_string())
}

fn fresh() -> Result<Store<Ledger>, Fault> {
    let err = |_| (11, 0);
    let root = env::current_dir().map_err(err)?;
    if !root.starts_with(env::temp_dir().canonicalize().map_err(err)?)
        || fs::read_dir(&root).map_err(err)?.next().is_some()
    {
        return Err((18, 0));
    }
    for name in ["market.deals", "market.needs"] {
        fs::File::options()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(root.join(name))
            .map_err(err)?;
    }
    let path = root.join("market.deals");
    Ok(
        Store::with_keys(path.to_str().ok_or((11, 0))?, root.join("keys"))
            .with_cache(root.join("cache")),
    )
}

fn execute(data: &[u8], out: &mut impl Write) -> Result<(), Fault> {
    let (version, code, blocks, queries, schedule): Batch =
        serde_json::from_slice(data).map_err(|_| (27, 0))?;
    if version != 1
        || !(1..=MAX).contains(&schedule.len())
        || blocks.len() > MAX
        || queries.len() > MAX
    {
        return Err((4, 0));
    }
    let spec: Value = serde_json::from_str(include_str!("../../then.json")).map_err(|_| (27, 0))?;
    if spec["code"] != json!(code) {
        return Err((31, 0));
    }
    let near: Vec<Vec<u8>> = serde_json::from_value(spec["near"].clone()).map_err(|_| (27, 0))?;
    let fragments: [String; 4] = near
        .into_iter()
        .map(String::from_utf8)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| (27, 0))?
        .try_into()
        .map_err(|_| (27, 0))?;
    let plan = compile(&code)?;
    let mut guard = plan.kernel()?;
    let actions = render(blocks)?;
    let reads = queries
        .into_iter()
        .map(read_args)
        .collect::<Result<Vec<_>, _>>()?;
    let mut remaining = LIMIT;
    for (i, &(conditional, kind, id)) in schedule.iter().enumerate() {
        if conditional > 1 {
            return Err((27, i));
        }
        let n = id as usize;
        let size = match kind {
            0 => actions.get(n).map(String::len),
            1 => reads.get(n).map(|(_, s)| s.len()),
            _ => None,
        }
        .ok_or((27, i))?;
        remaining = remaining.checked_sub(size + 1).ok_or((4, i))?;
    }
    let mut store = fresh()?;
    let mut previous = 0;
    for (i, (conditional, kind, id)) in schedule.into_iter().enumerate() {
        let run = guard.apply(&[u64::from(conditional), previous])?[0];
        let reply = if run == 0 {
            Err(json!({"error":"previous_call_failed"}).to_string())
        } else if kind == 0 {
            submit(&mut store, &actions[id as usize], &fragments)
        } else {
            let (name, arg) = &reads[id as usize];
            TOOL.data(&mut store, name, arg)
        };
        if reply
            .as_ref()
            .is_err_and(|s| s.contains("written but") || s.contains("revision uncertain"))
        {
            return Err((21, i));
        }
        previous = u64::from(reply.is_ok());
        writeln!(out, "{}", lines::line(reply)).map_err(|_| (21, i))?;
    }
    out.flush().map_err(|_| (21, 0))
}

fn main() -> ExitCode {
    if env::args().nth(1).as_deref() != Some("3") {
        return ExitCode::from(12);
    }
    let mut data = Vec::new();
    if io::stdin()
        .take(LIMIT as u64)
        .read_to_end(&mut data)
        .is_err()
        || data.len() >= LIMIT
    {
        return ExitCode::from(4);
    }
    match execute(&data, &mut io::BufWriter::new(io::stdout().lock())) {
        Ok(()) => ExitCode::SUCCESS,
        Err((e, i)) => {
            eprintln!("[-1,{e},{i}]");
            ExitCode::FAILURE
        }
    }
}
