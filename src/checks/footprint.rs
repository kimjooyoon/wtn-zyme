use super::{
    Value,
    cache::{ENTRIES, LOCKS, PARTS, TTL, leaf},
    json,
};

type Row = [u64; 3];

fn add(sum: &mut Row, [_, files, bytes]: Row) -> Option<()> {
    if (files == 0 && bytes != 0) || !bytes.is_multiple_of(512) {
        return None;
    }
    sum[1] = sum[1].checked_add(files)?;
    sum[2] = sum[2].checked_add(bytes)?;
    Some(())
}

fn profile(rows: &[Row], base: usize) -> Option<Value> {
    let [total, sweep, root, parts @ ..] = rows else {
        return None;
    };
    let [state, files, bytes] = *total;
    let visible = matches!(state, 1 | 3);
    if !matches!(state, 0..=3 | 5 | 6)
        || (visible && root[1] < LOCKS.len() as u64)
        || (!visible && (*total != [state, 0, 0] || *root != [6, 0, 0]))
        || root[0] != 6
    {
        return None;
    }
    let mut sum = [state, 0, 0];
    let mut idle = [3, 0, 0];
    add(&mut sum, *root)?;
    let mut entries = files;
    for (name, pair) in PARTS.into_iter().zip(parts.as_chunks::<2>().0) {
        let [kind, n, b] = pair[0];
        if pair[1][0] != 6
            || (!visible && kind != state)
            || (visible && !matches!(kind, 0 | 1 | 3))
            || (state == 3 && kind == 1)
            || ((!visible || kind == 0) && (n != 0 || b != 0 || pair[1] != [6, 0, 0]))
        {
            return None;
        }
        if visible && kind != 0 {
            entries = entries.checked_add(1 + u64::from(n != 0 && !leaf(name)))?;
        }
        if state == 3 {
            add(&mut idle, pair[0])?;
        }
        add(&mut sum, pair[0])?;
        add(&mut sum, pair[1])?;
    }
    if sum != *total || idle != *sweep || entries > ENTRIES as u64 {
        return None;
    }
    if !visible {
        return Some(json!([state, null]));
    }
    let top = rows
        .iter()
        .enumerate()
        .skip(2)
        .filter(|(_, row)| row[2] != 0)
        .max_by_key(|(i, row)| (row[2], std::cmp::Reverse(*i)))
        .map(|(i, row)| [(base + i) as u64, row[2]]);
    Some(json!([state, [files, bytes, idle[1], idle[2], top]]))
}

pub(super) fn rank(report: &Value) -> Option<Value> {
    let raw = report.as_array().filter(|r| r.len() == 27)?;
    let mut rows = [[0u64; 3]; 27];
    for (row, data) in rows.iter_mut().zip(raw) {
        let [a, b, c] = data.as_array()?.as_slice() else {
            return None;
        };
        *row = [a.as_u64()?, b.as_u64()?, c.as_u64()?];
    }
    let [21, TTL, enrolled @ 0..=1] = rows[0] else {
        return None;
    };
    let debug = profile(&rows[1..14], 1)?;
    let release = profile(&rows[14..], 14)?;
    Some(json!([62, 16, enrolled, debug, release, false]))
}
