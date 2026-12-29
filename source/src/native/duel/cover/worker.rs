use super::{Path, Result, Value, exchange, framing, json, market, peak, record};
use std::io::Write;
use wtn_zyme::proof_cover::ReplayCover;
#[path = "fixture.rs"]
mod fixture;

pub(super) fn run(bin: &Path, candidate: bool, packet: &Value) -> Result<()> {
    let Some([_, part]) = packet.as_array().map(Vec::as_slice) else {
        return Err("cover_input".into());
    };
    let f = fixture::build(part.as_bool().ok_or("cover_case")?);
    let all = f.rows.as_array().ok_or("cover_rows")?;
    let plan = candidate
        .then(|| ReplayCover::compile(&f.binding, &f.rows))
        .transpose()
        .map_err(|_| "cover_plan")?;
    let indices = (0..all.len()).collect::<Vec<_>>();
    let ids = match &plan {
        Some(c) => c.owners(&f.binding).ok_or("cover_owners")?,
        None => &indices,
    };
    let mut bytes = framing::start()?;
    for &i in ids {
        let q = json!({"id":i+1,"jsonrpc":"2.0","method":"tools/call","params":{"arguments":all[i],"name":"replay_checks"}});
        serde_json::to_writer(&mut bytes, &q)?;
        bytes.push(b'\n');
    }
    let root = std::env::current_dir()?;
    let cmd = market::pair(&root, bin, &f.deals, Some(&f.needs))?;
    let out = exchange(cmd, &bytes)?;
    let mut lines = out
        .strip_suffix(b"\n")
        .ok_or("cover_lf")?
        .split(|&x| x == 10);
    let init = record::record(lines.next().ok_or("cover_init")?)?;
    if init["id"] != 0
        || init["jsonrpc"] != "2.0"
        || init["result"]["protocolVersion"] != "2025-11-25"
        || init["result"]["capabilities"]["experimental"]["io.github.kimjooyoon/links"]["market"]
            != json!({"scope":"pinned_pair","review":"connection","retry_payment":false})
        || init.get("error").is_some()
    {
        return Err("cover_version".into());
    }
    let mut seen = Vec::new();
    for &i in ids {
        let mut page = record::record(lines.next().ok_or("cover_short")?)?;
        let m = &page["result"];
        if page["id"] != i + 1
            || page["jsonrpc"] != "2.0"
            || page.get("error").is_some()
            || m["isError"] == true
            || record::record(
                m["content"][0]["text"]
                    .as_str()
                    .ok_or("cover_text")?
                    .as_bytes(),
            )? != m["structuredContent"]
        {
            return Err("cover_response".into());
        }
        seen.push((&all[i], page["result"]["structuredContent"].take()));
    }
    if lines.next().is_some() {
        return Err("cover_tail".into());
    }
    let pages = if let Some(c) = &plan {
        c.project(&f.binding, c.seal(), &seen, 1 << 20)
            .ok_or("cover_project")?
    } else {
        serde_json::to_vec(&seen.into_iter().map(|(_, p)| p).collect::<Vec<_>>())?
    };
    let mut stdout = std::io::stdout().lock();
    stdout.write_all(b"[")?;
    stdout.write_all(&pages)?;
    stdout.write_all(b",")?;
    serde_json::to_writer(&mut stdout, ids)?;
    writeln!(stdout, ",{},{},{}]", bytes.len(), out.len(), peak()?)?;
    Ok(())
}
