use super::{Result, Value, check, hash};
use std::io::{BufRead, Read, Write};
use wtn_zyme::preview::Rows;

pub(super) fn evidence(rows: &[Value], selected: &Value) -> Result<()> {
    let mut entries = rows
        .iter()
        .filter(|r| r[0] == "preview_rows" && r[1] == selected[1]);
    let entry = entries.next().ok_or("projection_missing")?;
    let route = usize::from(selected[2] == 118);
    check(
        entries.next().is_none()
            && entry[8].is_string()
            && entry[8] == selected[5]
            && entry[2] == selected[3][0]
            && entry[3][route] == selected[3][3],
        "projection_scope",
    )
}

pub(super) fn stamp(keys: [&str; 3], row: &Value) -> Result<String> {
    Ok(hash(&serde_json::to_vec(&(
        "zyme.preview_rows.1",
        keys,
        row,
    ))?))
}

fn query(
    input: &[u8],
    pin: &str,
    index: &Rows<'_>,
    output: &mut Vec<u8>,
) -> std::result::Result<(), wtn_zyme::Fault> {
    let (op, expected, page, start, take, cap): (u8, &str, usize, usize, usize, usize) =
        serde_json::from_slice(input).map_err(|_| (27, 0))?;
    if op != 76 || expected != pin {
        return Err((27, 1));
    }
    index.select([page, start, take, cap], output)
}

pub(super) fn serve(
    pin: &str,
    row: &Value,
    answer: &[u8],
    mut input: impl BufRead,
    mut output: impl Write,
) -> Result<()> {
    let index = Rows::index(answer).ok_or("projection_index")?;
    let pages = index.counts().len();
    check(
        row[3][0] == pages && row[3][3] == answer.len(),
        "projection_scope",
    )?;
    serde_json::to_writer(
        &mut output,
        &(76, pin, &row[2], pages, answer.len(), 4096, false),
    )?;
    output.write_all(b"\n")?;
    output.flush()?;
    let mut line = Vec::with_capacity(160);
    let mut page = Vec::with_capacity(4096);
    loop {
        line.clear();
        let n = (&mut input).take(161).read_until(b'\n', &mut line)?;
        if n == 0 {
            return Ok(());
        }
        check(n <= 160 && line.last() == Some(&10), "projection_line")?;
        match query(&line, pin, &index, &mut page) {
            Ok(()) => output.write_all(&page)?,
            Err((code, field)) => serde_json::to_writer(&mut output, &(-1, code, field))?,
        }
        output.write_all(b"\n")?;
        output.flush()?;
    }
}
