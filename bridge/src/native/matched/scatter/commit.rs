use super::*;
#[cfg(test)]
mod tests;
use wtn_zyme::book::{fused, post};

fn statements<const OP: u8>(
    pending: &mut fused::Pending<'_, impl Read, OP>,
    scope: &Scope,
) -> R<Writes> {
    let count = pending.count_words();
    let mut rows = String::with_capacity(count * 16);
    let (n, names) = authorize(pending, scope, |i, e| {
        post::statement(&mut rows, e).ok_or((27, i))?;
        rows.push('\n');
        Ok(())
    })?;
    if n != count {
        return Err((25, 0));
    }
    Ok(Writes { rows, n, names })
}

fn prepare<'a>(
    input: impl Read,
    header: &'a mut Vec<u8>,
    scope: &Scope,
    pin: &'a Revision,
    tag: &'a Revision,
) -> R<(Writes, Map<'a>)> {
    let mut pending = fused::Pending::start(input, header, pin, tag)?;
    let checked = statements(&mut pending, scope);
    let reads = pending.verify_directory()?;
    permit(scope, &reads)?;
    Ok((checked?, reads))
}

impl Host {
    pub fn commit_phases(
        dir: &Path,
        scope: Scope,
        expected: Revision,
        tag: Revision,
        input: impl Read,
        mut out: impl Write,
    ) -> R<()> {
        let mut header = Vec::new();
        let mut pending = fused::Pending::start_phase(input, &mut header, &expected, &tag)?;
        let checked = statements(&mut pending, &scope);
        let reads = pending.verify_phase()?;
        scope.permit_phases(reads.bounds())?;
        let batch = checked?;
        let n = batch.n;
        let mut host = Self::open(dir, scope)?;
        let (revision, mut store) = host.commit_matched(true, expected, batch)?;
        let doc = store
            .retained(&revision)
            .map_err(|_| (21, 0))?
            .ok_or((21, 0))?;
        let rows = reads.projected(&doc.book).map_err(|(_, at)| (21, at))?;
        writeln!(out, "{{\"added\":{n}}}")
            .and_then(|_| out.write_all(&rows))
            .and_then(|_| out.flush())
            .map_err(|_| (21, 0))
    }

    pub fn commit_map(
        dir: &Path,
        scope: Scope,
        expected: Revision,
        tag: Revision,
        input: impl Read,
        mut out: impl Write,
    ) -> R<()> {
        let mut header = Vec::new();
        let (batch, reads) = prepare(input, &mut header, &scope, &expected, &tag)?;
        let n = batch.n;
        let mut host = Self::open(dir, scope)?;
        let (revision, mut store) = host.commit_matched(true, expected, batch)?;
        let doc = store
            .retained(&revision)
            .map_err(|_| (21, 0))?
            .ok_or((21, 0))?;
        writeln!(out, "{{\"added\":{n}}}").map_err(|_| (21, 0))?;
        Source::projected(doc)
            .emit(&reads, out)
            .map_err(|(_, at)| (21, at))
    }
}
