use serde_json::Value;

pub(super) fn mix(rows: &[Value], stride: usize, salt: usize) -> crate::Result<Vec<Value>> {
    let (triples, tail) = rows.as_chunks::<3>();
    if triples.is_empty() || !tail.is_empty() {
        return Err("recovery_mix_triples".into());
    }
    let mut next = salt
        .checked_rem(stride)
        .map(|r| if r == 0 { 0 } else { stride - r });
    let mut omit = true;
    let mut selected = Vec::with_capacity(triples.len());
    for (index, [valid, omitted, resplit]) in triples.iter().enumerate() {
        let row = if next == Some(index) {
            next = index.checked_add(stride);
            let miss = if omit { omitted } else { resplit };
            omit = !omit;
            miss
        } else {
            valid
        };
        selected.push(row.clone());
    }
    Ok(selected)
}

#[cfg(test)]
mod tests {
    use super::super::cases::cases;
    use super::*;

    #[test]
    fn zero_and_one_strides_select_opposite_extremes() {
        let rows = cases(6, 97).unwrap();
        for salt in [0, 1, usize::MAX] {
            let valid = mix(&rows, 0, salt).unwrap();
            let invalid = mix(&rows, 1, salt).unwrap();
            assert_eq!(valid, [0usize, 3, 6, 9, 12, 15].map(|i| rows[i].clone()));
            assert_eq!(invalid, [1usize, 5, 7, 11, 13, 17].map(|i| rows[i].clone()));
        }
    }

    #[test]
    fn fourths_alternate_on_misses_and_preserve_order() {
        let rows = cases(12, 0).unwrap();
        let expected = [0usize, 3, 6, 10, 12, 15, 18, 23, 24, 27, 30, 34].map(|i| rows[i].clone());
        let first = mix(&rows, 4, 1).unwrap();
        assert_eq!(first, expected);
        assert_eq!(mix(&rows, 4, 1).unwrap(), first);
        assert_eq!(mix(&rows, 4, 5).unwrap(), first);
    }

    #[test]
    fn sixteenths_cross_two_periods_with_an_extreme_salt() {
        let rows = cases(34, u64::MAX).unwrap();
        let out = mix(&rows, 16, usize::MAX).unwrap();
        assert_eq!(out.len(), 34);
        for (index, row) in out.iter().enumerate() {
            let variant = match index {
                1 | 33 => 1,
                17 => 2,
                _ => 0,
            };
            assert_eq!(row, &rows[3 * index + variant]);
        }
        assert_eq!(out, mix(&rows, 16, 15).unwrap());
    }

    #[test]
    fn large_stride_does_not_wrap_to_another_miss() {
        let rows = cases(3, 0).unwrap();
        assert_eq!(
            mix(&rows, usize::MAX, usize::MAX - 1).unwrap(),
            [0usize, 4, 6].map(|i| rows[i].clone())
        );
    }

    #[test]
    fn empty_or_partial_triples_fail_before_selection() {
        let rows = cases(2, 0).unwrap();
        for n in [0, 1, 2, 4, 5] {
            for stride in [0, 1, 4, 16] {
                assert!(mix(&rows[..n], stride, 0).is_err());
            }
        }
    }
}
