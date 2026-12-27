use super::*;
#[cfg(test)]
mod tests;
use wtn_zyme::book::{fused, post};

fn prepare<'a>(
    input: &'a [u8],
    scope: &Scope,
    pin: &Revision,
    tag: &Revision,
) -> R<(Writes, fused::Commit<'a>)> {
    let program = fused::Commit::open(input, pin, tag)?;
    permit(scope, program.reads())?;
    let mut rows = String::with_capacity(program.writes().len() * 16);
    let (n, names) = authorize(program.writes(), scope, |i, e| {
        post::statement(&mut rows, e).ok_or((27, i))?;
        rows.push('\n');
        Ok(())
    })?;
    Ok((Writes { rows, n, names }, program))
}

impl Host {
    pub fn commit_map(
        dir: &Path,
        scope: Scope,
        expected: Revision,
        tag: Revision,
        input: impl Read,
        mut out: impl Write,
    ) -> R<()> {
        let frame = packet_bytes(input, fused::extent)?;
        let (batch, program) = prepare(&frame, &scope, &expected, &tag)?;
        let n = batch.n;
        let mut host = Self::open(dir, scope)?;
        let (revision, mut store) = host.commit_matched(true, expected, batch)?;
        let doc = store
            .retained(&revision)
            .map_err(|_| (21, 0))?
            .ok_or((21, 0))?;
        writeln!(out, "{{\"added\":{n}}}").map_err(|_| (21, 0))?;
        Source::Projected(doc)
            .emit(program.reads(), out)
            .map_err(|(_, at)| (21, at))
    }
}
