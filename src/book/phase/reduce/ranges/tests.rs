use super::*;
use crate::book::phase::{encode, json, seal};

fn compare(book: &PhaseBook, spans: &[[i32; 4]]) {
    let mut frame = encode(&[14; 32], &json!(1), &json!(spans)).unwrap();
    for mask in 1..=7 {
        frame[2] = mask;
        let plan = Plan::open(&frame, &seal(&frame)).unwrap();
        let parts = plan.spans().flat_map(|s| book.ranges(s)).count();
        assert_eq!(
            plan.indexed_run_count(book),
            (mask != 1 && plan.shape()[1] >= MIN && parts * 2 <= plan.shape()[1]).then_some(parts)
        );
        let expected = plan.projected(&book.book);
        assert_eq!(plan.indexed_ranges(book), expected, "{mask} {spans:?}");
        assert_eq!(plan.indexed(book), expected);
    }
}

fn check_span(state: &PhaseBook, row: Span) {
    let mut pos = 0;
    for (key, n) in state.ranges(row) {
        assert!(n > 0 && n.is_multiple_of(row.weight as usize));
        for _ in 0..n / row.weight as usize {
            assert!(pos < row.len);
            assert_eq!(
                state.label(row.id(pos)),
                [None, Some("offered"), Some("cancelled")][key as usize]
            );
            pos += 1;
        }
    }
    assert_eq!(pos, row.len);
}

#[test]
fn every_bit_offset_and_direction_has_the_original_run_boundary() {
    let mut r = 0x41f2_e431_727a_12bcu64;
    for i in 0..512 {
        let offered = match i {
            0 => 0,
            1 => u64::MAX,
            _ => r,
        };
        r = r.wrapping_mul(6364136223846793005).wrapping_add(1);
        let cancelled = if i == 0 { 0 } else { r & !offered };
        let at =
            |k| u16::from((offered >> k & 1u64) != 0) + 2 * u16::from((cancelled >> k & 1u64) != 0);
        for bit in 0usize..64 {
            for rev in [false, true] {
                let (key, run) = band([offered, cancelled], bit, rev);
                let expected = at(bit);
                let n = if rev { bit + 1 } else { 64 - bit };
                let width = (0..n)
                    .take_while(|&i| at(if rev { bit - i } else { bit + i }) == expected)
                    .count();
                assert_eq!((key, run), (expected, width));
            }
        }
    }
}

#[test]
fn holes_and_rejected_updates_preserve_the_weighted_order() {
    let mut book = PhaseBook::default();
    for (ok, e) in [
        (0, [5, 0, 0, 9]),
        (1, [2, 0, 0, 200_000]),
        (1, [5, 0, 65535, 20]),
        (0, [6, 1, 65535, 0]),
        (1, [5, 0, 6145, 10]),
        (1, [6, 0, 6145, 0]),
        (0, [6, 0, 6145, 0]),
        (1, [5, 0, 65534, 20]),
        (1, [5, 0, 0, 20]),
        (1, [5, 0, 1024, 40]),
        (1, [6, 0, 0, 0]),
    ] {
        assert_eq!(book.apply(e).unwrap()[0], ok);
        for (lo, hi) in [
            (0, 32767),
            (32768, 65535),
            (1, 6145),
            (1024, 6144),
            (0, 127),
            (0, 126),
        ] {
            let n = hi - lo + 1;
            for (first, step) in [(lo, 1), (hi, -1)] {
                check_span(
                    &book,
                    Span {
                        start: first as u16,
                        step,
                        len: n as u16,
                        weight: 1,
                    },
                );
                compare(&book, &[[first, step, n, 1]]);
            }
        }
        compare(
            &book,
            &[
                [0, 0, 1, 11],
                [6145, -1, 6146, 2],
                [1, 1, 6410, 2],
                [65535, -65535, 2, 7],
                [0, 3, 129, 5],
            ],
        );
    }
}

#[test]
fn repeated_and_fragmented_runs_preserve_layout_through_the_dense_cut() {
    let mut state = PhaseBook::default();
    assert_eq!(state.apply([2, 0, 0, 200_000]).unwrap()[0], 1);
    for i in 0..2048 {
        assert_eq!(state.apply([5, 0, i, 10]).unwrap()[0], 1);
        if i % 2 == 0 {
            assert_eq!(state.apply([6, 0, i, 0]).unwrap()[0], 1);
        }
    }
    for n in [1, 2, 3, 5, 7, 8, 11, 15, 16] {
        compare(&state, &[[2047, -1, 1024, n], [0, 1, 1024, n]]);
    }
    compare(&state, &[[1023, -1, 64, 1]; 512]);
    compare(&state, &[[0, 1, 32768, 1]]);
    compare(&state, &[[1024, 0, 1, 64]; 512]);
    for limit in [54, 55, 63, 64, 65, 127, 128, 255, 256, 512, 513] {
        compare(&state, &[[0, 1, limit, 1], [2048, 1, 6 * limit + 3, 1]]);
    }
}
