use super::*;
use lines::{Document, Text};
use projection::Projection;
use serde_json::Value;

fn snapshot(updated: bool) -> Projection {
    let mut doc = Projection::new(Text::Memory(String::new()));
    let mut offset = 0;
    let mut add = |line: &str| {
        doc.add(offset, line).unwrap();
        offset += line.len() as u64 + 1;
    };
    add("deposit a0 800");
    add("grant a64 20");
    add("deposit a63 42");
    add("deposit a65535 19");
    add("offer c65535 a65535 5");
    add("offer c9 a64 7");
    add("offer c10 a64 2");
    add("offer c2 a63 4");
    for id in 100..=152 {
        add(&format!("offer c{id} a0 6"));
    }
    if updated {
        add("cancel c100 a0");
        add("offer c153 a0 7");
        add("cancel c10 a64");
        add("offer c11 a64 3");
        add("grant a128 11");
    }
    doc
}

fn reads(rows: &[Query]) -> Reads {
    let mut ids = Reads::default();
    for &(actor, cursor) in rows {
        ids.push(actor, cursor).unwrap();
    }
    assert!(ids.queries().eq(rows.iter().copied()));
    ids
}

fn irregular() -> Vec<Query> {
    let mut rows = Vec::new();
    for (i, from) in [None, Some(10), Some(100), Some(0), Some(1), None]
        .into_iter()
        .enumerate()
    {
        rows.push((0, from));
        if i == 5 {
            break;
        }
        rows.extend([
            (64, [Some(10), Some(1), None, Some(0), Some(10)][i]),
            (128, Some([0, 9, 65535, 23, 1][i])),
            (63, Some(2)),
            (65535, [Some(65535), Some(6), None, Some(6553), Some(0)][i]),
            (0, Some(150)),
            (64, Some([9, 2, 8, 11_111, 65535][i])),
        ]);
    }
    rows
}

fn equivalent(doc: &Projection, rows: &[Query]) -> Vec<u8> {
    let view = doc.book.holdings();
    let mut expected = Vec::new();
    send(rows.iter().copied(), false, &mut expected, |query, row| {
        render(doc, &view, query, row)
    })
    .unwrap();
    for fold in [false, true] {
        let mut out = Vec::new();
        project(doc, &view, reads(rows), fold, &mut out).unwrap();
        assert_eq!(out, expected, "fold={fold}");
    }
    assert_eq!(expected.last(), Some(&b'\n'));
    assert_eq!(expected.iter().filter(|&&b| b == b'\n').count(), rows.len());
    expected
}

fn row(bytes: &[u8], index: usize) -> Value {
    serde_json::from_slice(bytes.split(|&b| b == b'\n').nth(index).unwrap()).unwrap()
}

#[test]
fn equivalent_cursors_and_colliding_slots_keep_page_boundaries() {
    let doc = snapshot(false);
    let rows = irregular();
    assert_eq!(doc.book.holdings().period(reads(&rows).queries()), Some(7));
    let bytes = equivalent(&doc, &rows);
    assert_eq!(row(&bytes, 0)["held"][50]["more"], "balance a0 c150");
    assert_eq!(row(&bytes, 1)["held"][0]["claim"], "c10");
    assert_eq!(row(&bytes, 2)["who"], "a128");
    assert_eq!(row(&bytes, 2)["has"], 0);
    assert_eq!(row(&bytes, 3)["who"], "a63");
    assert_eq!(row(&bytes, 4)["held"][0]["claim"], "c65535");
    assert_eq!(row(&bytes, 5)["held"][0]["claim"], "c150");
    assert_eq!(row(&bytes, 6)["held"][0]["claim"], "c9");
    assert_eq!(row(&bytes, 35), row(&bytes, 0));
}

#[test]
fn late_cursor_change_and_long_nonperiodic_aliases() {
    let doc = snapshot(false);
    let mut rows = irregular();
    rows[35] = (0, Some(151));
    assert_eq!(doc.book.holdings().period(reads(&rows).queries()), None);
    let bytes = equivalent(&doc, &rows);
    assert_eq!(row(&bytes, 35)["held"][0]["claim"], "c151");
    let mut distinct: Vec<Query> = (0..37u16)
        .map(|i| (i * 64, (!i.is_multiple_of(3)).then_some(i * 13)))
        .collect();
    distinct.extend([(65535, Some(65535)), (0, None), (64, Some(10))]);
    let bytes = equivalent(&doc, &distinct);
    for (i, &(actor, _)) in distinct.iter().enumerate() {
        assert_eq!(row(&bytes, i)["who"], format!("a{actor}"));
    }
}

#[test]
fn equal_page_offsets_do_not_reuse_data_from_another_snapshot() {
    let mut rows = irregular();
    rows[35] = (0, Some(151));
    let mut doc = snapshot(false);
    assert_eq!(doc.book.holdings().period(reads(&rows).queries()), None);
    let before = equivalent(&doc, &rows);
    doc = snapshot(true);
    assert_eq!(doc.book.holdings().period(reads(&rows).queries()), None);
    let after = equivalent(&doc, &rows);
    assert_eq!(row(&after, 0)["held"][0]["claim"], "c101");
    assert_eq!(row(&after, 0)["held"][50]["more"], "balance a0 c151");
    assert_eq!(row(&after, 1)["held"][0]["claim"], "c11");
    assert_eq!(row(&after, 2)["has"], 11);
    assert_ne!(before, after);
    doc = snapshot(false);
    assert_eq!(equivalent(&doc, &rows), before);
}

struct Cut {
    bytes: Vec<u8>,
    limit: usize,
}

impl Write for Cut {
    fn write(&mut self, src: &[u8]) -> std::io::Result<usize> {
        let n = src.len().min(self.limit - self.bytes.len());
        if n == 0 && !src.is_empty() {
            return Err(std::io::ErrorKind::BrokenPipe.into());
        }
        self.bytes.extend_from_slice(&src[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Err(std::io::ErrorKind::BrokenPipe.into())
    }
}

#[test]
fn partial_write_and_flush_report_the_original_row_and_exact_prefix() {
    let doc = snapshot(false);
    let view = doc.book.holdings();
    let mut rows = irregular();
    for last in [None, Some(151)] {
        rows[35] = (0, last);
        let bytes = equivalent(&doc, &rows);
        let starts: Vec<_> = std::iter::once(0)
            .chain(
                bytes
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &b)| (b == b'\n').then_some(i + 1)),
            )
            .collect();
        for (index, limit) in [
            (0, 0),
            (0, 517),
            (1, starts[1]),
            (19, starts[19] + 5),
            (35, bytes.len() - 1),
            (rows.len(), bytes.len()),
        ] {
            for fold in [false, true] {
                let mut out = Cut {
                    bytes: Vec::new(),
                    limit,
                };
                let result = project(&doc, &view, reads(&rows), fold, &mut out);
                assert_eq!(result, Err((11, index)), "fold={fold} limit={limit}");
                assert_eq!(out.bytes, bytes[..limit]);
            }
        }
    }
}
