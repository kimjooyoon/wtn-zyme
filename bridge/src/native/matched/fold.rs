use super::*;

#[cfg(test)]
mod fold_tests;
mod gather;
pub(super) use gather::emit as emit_pages;

pub(super) fn render(
    doc: &projection::Projection,
    view: &Held<'_>,
    (id, from): Query,
    row: &mut Vec<u8>,
) -> R<()> {
    let [free, earned] = doc.book.balance(id);
    row.extend_from_slice(br#"{"can_withdraw":"#);
    if free == 0 {
        row.extend_from_slice(b"null");
    } else {
        write!(row, "{earned}").map_err(|_| (11, 0))?;
    }
    write!(row, r#","has":{},"held":["#, free + earned).map_err(|_| (11, 0))?;
    holdings(view, id, from, row).map_err(|_| (11, 0))?;
    write!(row, r#"],"today":0,"who":"a{id}"}}"#).map_err(|_| (11, 0))
}

pub(super) fn direct(
    doc: &projection::Projection,
    view: &Held<'_>,
    ids: impl ExactSizeIterator<Item = Query>,
    out: impl Write,
) -> R<()> {
    send(ids, true, out, |query, row| render(doc, view, query, row))
}

pub(super) fn project(
    doc: &projection::Projection,
    view: &Held<'_>,
    ids: Reads,
    fold: bool,
    out: impl Write,
) -> R<()> {
    if fold {
        if let Some(period) = view.period(ids.queries()) {
            return emit(doc, view, ids.queries(), period, out);
        }
        let [n, _, cursors] = ids.layout();
        if cursors > 0 && n >= 16 {
            return gather::emit(doc, view, ids.replay(), out);
        }
    }
    direct(doc, view, ids.replay(), out)
}

pub(super) fn emit(
    doc: &projection::Projection,
    view: &Held<'_>,
    ids: impl ExactSizeIterator<Item = Query> + Clone,
    period: usize,
    mut out: impl Write,
) -> R<()> {
    let n = ids.len();
    if period == 0 || period > n {
        return Err((4, period));
    }
    if n == period {
        return direct(doc, view, ids, out);
    }
    let mut tape = Vec::with_capacity(period);
    let mut space = 65536;
    for (i, query) in ids.clone().take(period).enumerate() {
        let mut row = Vec::with_capacity(96);
        render(doc, view, query, &mut row).map_err(|(c, _)| (c, i))?;
        row.push(b'\n');
        if row.len() > 8192 || row.len() > space {
            drop(tape);
            return direct(doc, view, ids, out);
        }
        space -= row.len();
        tape.push(row.into_boxed_slice());
    }
    for (i, row) in tape.iter().cycle().take(n).enumerate() {
        out.write_all(row).map_err(|_| (11, i))?;
    }
    out.flush().map_err(|_| (11, n))
}
