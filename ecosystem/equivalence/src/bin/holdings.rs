use deals::{Ledger, Place};
use lines::Store;
use std::{
    env, fs,
    io::{self, Read, Write},
    os::unix::fs::MetadataExt,
    process::ExitCode,
};
use wtn_zyme::{Fault, compile};

fn run(data: &[u8], out: &mut impl Write) -> Result<(), Fault> {
    let (version, code, actor, cap, ceiling): (u8, Vec<u8>, Vec<u8>, u64, u64) =
        serde_json::from_slice(data).map_err(|_| (27, 0))?;
    if version != 1 || !(1..=2048).contains(&cap) || code.len() > 4096 {
        return Err((4, 0));
    }
    let actor = std::str::from_utf8(&actor).map_err(|_| (27, 2))?;
    if actor.is_empty()
        || actor.len() > 100
        || !actor
            .chars()
            .all(|c| matches!(c, 'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '.' | '가'..='힣'))
    {
        return Err((27, 2));
    }
    lines::events::name(actor, 100).map_err(|_| (27, 2))?;
    let plan = compile(&code)?;
    let mut policy = plan.kernel()?;
    if policy.width() != 2 || plan.arity() != 8 {
        return Err((26, 0));
    }
    let graph = plan.graph();
    let Some(nodes) = graph[2].as_array().filter(|n| n.len() <= 1024) else {
        return Err((4, 0));
    };
    if nodes[nodes.len() - 2][2] != 1 || nodes[nodes.len() - 1][2] != 4 {
        return Err((26, 0));
    }
    let ioerr = |_| (11, 0);
    let root = env::current_dir().map_err(ioerr)?;
    let file = root.join("market.deals");
    let meta = fs::symlink_metadata(&file).map_err(ioerr)?;
    if !root.starts_with(env::temp_dir().canonicalize().map_err(ioerr)?)
        || !meta.is_file()
        || meta.nlink() != 1
    {
        return Err((18, 0));
    }
    let mut store = Store::<Ledger>::with_keys(file.to_str().ok_or((11, 0))?, file.clone())
        .with_cache(root.join("cache"));
    let doc = store.read().map_err(|_| (10, 0))?;
    let cash = doc.purse(&Place::Person(actor.into()));
    let available = if cash.free == 0 {
        "null".into()
    } else {
        cash.earned.to_string()
    };
    let header = format!(
        "{{\"can_withdraw\":{available},\"has\":{},\"held\":[",
        cash.sum()
    );
    let actor_json = serde_json::to_string(actor).map_err(|_| (27, 2))?;
    let tail = format!("],\"today\":{},\"who\":{actor_json}}}\n", doc.day);
    let mut claims = doc.list(&format!("of {actor}"), "").peekable();
    let mut state = 0;
    for page in 1..=cap {
        out.write_all(header.as_bytes()).map_err(ioerr)?;
        let mut fields = [page + 1, cap, 0, ceiling, state, 0, 0, 0];
        for (n, (_, id, claim)) in claims.by_ref().take(50).enumerate() {
            if n > 0 {
                out.write_all(b",").map_err(ioerr)?;
            }
            serde_json::to_writer(&mut *out, &claim.answer(&id, None)).map_err(|_| (11, 0))?;
            for (slot, purse) in fields[5..]
                .iter_mut()
                .zip([claim.reward, claim.bond, claim.stake])
            {
                *slot = slot.checked_add(purse.sum()).ok_or((7, n))?;
            }
        }
        if let Some((cursor, ..)) = claims.peek() {
            fields[2] = 1;
            out.write_all(b",{\"more\":").map_err(ioerr)?;
            serde_json::to_writer(&mut *out, &format!("balance {actor} {cursor}"))
                .map_err(|_| (11, 0))?;
            out.write_all(b"}").map_err(ioerr)?;
        }
        out.write_all(tail.as_bytes()).map_err(ioerr)?;
        let answer = policy.apply(&fields)?;
        state = answer[0];
        if fields[2] == 0 || answer[1] == 0 {
            break;
        }
    }
    out.flush().map_err(ioerr)
}

fn main() -> ExitCode {
    if env::args().nth(1).as_deref() != Some("0") {
        return ExitCode::from(12);
    }
    let mut data = Vec::new();
    if io::stdin().take(65536).read_to_end(&mut data).is_err() || data.len() >= 65536 {
        return ExitCode::from(4);
    }
    let mut out = io::BufWriter::new(io::stdout().lock());
    match run(&data, &mut out) {
        Ok(()) => ExitCode::SUCCESS,
        Err((code, i)) => {
            eprintln!("[-1,{code},{i}]");
            ExitCode::FAILURE
        }
    }
}
