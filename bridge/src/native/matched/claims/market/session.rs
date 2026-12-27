use super::*;
use std::io::{BufRead, Seek};

fn emit(out: &mut impl Write, value: &Value) -> R<()> {
    serde_json::to_writer(&mut *out, value).map_err(|_| (11, 0))?;
    out.write_all(b"\n")
        .and_then(|_| out.flush())
        .map_err(|_| (11, 0))
}

fn control(input: &mut impl BufRead, buf: &mut Vec<u8>) -> R<Value> {
    buf.clear();
    input
        .take(193)
        .read_until(b'\n', buf)
        .map_err(|_| (13, 0))?;
    if buf.is_empty() {
        return Err((18, 0));
    }
    if buf.len() > 192 {
        return Err((4, 0));
    }
    if buf.pop() != Some(b'\n') {
        return Err((27, 0));
    }
    read(buf.as_slice())
}

impl Host {
    pub fn market_session(
        dir: &Path,
        scope: Scope,
        pin: Revision,
        encoded: &[u8],
        mut input: impl BufRead,
        mut out: impl Write,
    ) -> R<()> {
        let policy = Policy::parse(&read(encoded)?)?;
        if scope.words() != policy.ceiling() {
            return Err((18, 0));
        }
        let mut host = Self::access(dir, scope, false)?;
        let (choice, rev) = host.pick(policy, &pin)?;
        emit(&mut out, &choice.draft)?;
        let mut buf = Vec::with_capacity(193);
        for page in 0..=2048 {
            let v = control(&mut input, &mut buf)?;
            let Some([op, a, b]) = v.as_array().map(Vec::as_slice) else {
                return Err((27, 0));
            };
            if *op == 94 {
                if page == 2048 {
                    return Err((4, page));
                }
                let at = a.as_u64().ok_or((27, 1))?;
                let take = b.as_u64().ok_or((27, 2))?;
                emit(&mut out, &choice.page(at as usize, take as usize)?)?;
                continue;
            }
            if *op != 92 {
                return Err((18, 0));
            }
            market::approve(&choice.draft, &pin, a, b)?;
            if !input.fill_buf().map_err(|_| (13, 0))?.is_empty() {
                return Err((27, 0));
            }
            let (mut file, _) = host.lock(true)?;
            file.rewind().map_err(|_| (10, 0))?;
            market::unchanged(&mut file, &pin)?;
            drop(file);
            return host.finish_market(policy, choice, &rev, out);
        }
        Err((4, 0))
    }
}
