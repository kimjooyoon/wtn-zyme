use deals::Ledger;
use lines::Store;
use serde_json::json;
use std::{
    env, fs,
    io::{self, Read, Write},
    os::unix::fs::MetadataExt,
    process::ExitCode,
};
use wtn_zyme::{Fault, compile};

fn scan(request: &[u8], output: &mut impl Write) -> Result<(), Fault> {
    let (version, code, cap, minimum): (u8, Vec<u8>, u64, u64) =
        serde_json::from_slice(request).map_err(|_| (27, 0))?;
    if version != 1 || !(1..=2048).contains(&cap) || code.len() > 4096 {
        return Err((4, 0));
    }
    let plan = compile(&code)?;
    let mut kernel = plan.kernel()?;
    if kernel.width() != 1 || plan.arity() != 5 {
        return Err((26, 0));
    }
    let g = plan.graph();
    let Some(nodes) = g[2].as_array().filter(|n| n.len() <= 1024) else {
        return Err((4, 0));
    };
    if nodes.last().is_none_or(|n| n[2] != 4) {
        return Err((26, 0));
    }
    let fail = |_| (11, 0);
    let root = env::current_dir().map_err(fail)?;
    let file = root.join("market.deals");
    let meta = fs::symlink_metadata(&file).map_err(fail)?;
    if !root.starts_with(env::temp_dir().canonicalize().map_err(fail)?)
        || !meta.is_file()
        || meta.nlink() != 1
    {
        return Err((18, 0));
    }
    let mut store = Store::<Ledger>::with_keys(file.to_str().ok_or((11, 0))?, file.clone())
        .with_cache(root.join("cache"));
    let doc = store.read().map_err(|_| (10, 0))?;
    let mut entries = doc.list("offers", "").peekable();
    for page in 1..=cap {
        let mut last = 0;
        output.write_all(b"[").map_err(fail)?;
        for (count, (_, id, claim)) in entries.by_ref().take(50).enumerate() {
            if count > 0 {
                output.write_all(b",").map_err(fail)?;
            }
            serde_json::to_writer(&mut *output, &claim.answer(&id, None)).map_err(|_| (11, 0))?;
            last = claim.reward.sum();
        }
        let more = entries.peek();
        if let Some((place, ..)) = more {
            output.write_all(b",").map_err(fail)?;
            serde_json::to_writer(&mut *output, &json!({"more":format!("offers {place}")}))
                .map_err(|_| (11, 0))?;
        }
        output.write_all(b"]\n").map_err(fail)?;
        let inputs = [page + 1, cap, u64::from(more.is_some()), last, minimum];
        if kernel.apply(&inputs)?[0] == 0 || more.is_none() {
            break;
        }
    }
    output.flush().map_err(fail)
}

fn main() -> ExitCode {
    if env::args().nth(1).as_deref() != Some("0") {
        return ExitCode::from(12);
    }
    let mut request = Vec::new();
    if io::stdin().take(65536).read_to_end(&mut request).is_err() || request.len() >= 65536 {
        return ExitCode::from(4);
    }
    let mut output = io::BufWriter::new(io::stdout().lock());
    match scan(&request, &mut output) {
        Ok(()) => ExitCode::SUCCESS,
        Err((code, i)) => {
            eprintln!("[-1,{code},{i}]");
            ExitCode::FAILURE
        }
    }
}
