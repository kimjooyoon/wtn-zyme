use super::*;
#[cfg(test)]
mod tests;
use wtn_zyme::book::{fused, post};

fn prepare<'a>(
    input: impl Read,
    header: &'a mut Vec<u8>,
    scope: &Scope,
    pin: &'a Revision,
    tag: &'a Revision,
) -> R<(Writes, Map<'a>)> {
    let mut pending = fused::Pending::start(input, header, pin, tag)?;
    let count = pending.count_words();
    let mut rows = String::with_capacity(count * 16);
    let checked = authorize(&mut pending, scope, |i, e| {
        post::statement(&mut rows, e).ok_or((27, i))?;
        rows.push('\n');
        Ok(())
    });
    let reads = pending.verify_directory()?;
    permit(scope, &reads)?;
    let (n, names) = checked?;
    if n != count {
        return Err((25, 0));
    }
    Ok((Writes { rows, n, names }, reads))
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
