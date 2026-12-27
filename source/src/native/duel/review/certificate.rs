pub(super) fn compare(
    full: &[bool],
    sent: &[usize],
    screened: &[bool],
    ticket: &[bool],
) -> crate::Result<usize> {
    if full.is_empty() || full.len() != ticket.len() || sent.len() != screened.len() {
        return Err("certificate_length".into());
    }
    if full != ticket {
        return Err("certificate_ticket".into());
    }
    let ordinary = full
        .iter()
        .enumerate()
        .filter_map(|(i, &ok)| ok.then_some(i));
    if !ordinary.eq(sent.iter().copied()) {
        return Err("certificate_indices".into());
    }
    if screened.contains(&false) {
        return Err("certificate_outcome".into());
    }
    Ok(full.len() - sent.len())
}

#[cfg(test)]
mod tests {
    use super::compare;

    fn masks(n: usize) -> Vec<Vec<bool>> {
        (0..1usize << n)
            .map(|mask| (0..n).map(|bit| mask & (1 << bit) != 0).collect())
            .collect()
    }

    #[test]
    fn all_masks_through_six_rows_match_integer_oracle() {
        let mut checked = 0;
        let mut accepted = 0;
        for n in 1..=6 {
            let domain = masks(n);
            for keys in 0..domain.len() {
                let sent: Vec<_> = (0..n).filter(|&i| keys & (1 << i) != 0).collect();
                let responses = masks(sent.len());
                for (reply, screened) in responses.iter().enumerate() {
                    for (baseline, full) in domain.iter().enumerate() {
                        for (saved, ticket) in domain.iter().enumerate() {
                            let valid =
                                baseline == keys && saved == keys && reply + 1 == responses.len();
                            let want = valid.then_some(n - baseline.count_ones() as usize);
                            let got = compare(full, &sent, screened, ticket).ok();
                            assert_eq!(got, want, "{n} {baseline} {keys} {reply} {saved}");
                            checked += 1;
                            accepted += usize::from(got.is_some());
                        }
                    }
                }
            }
        }
        assert_eq!((checked, accepted), (3_257_436, 126));
    }

    #[test]
    fn empty_selection_requires_every_row_to_be_changed_terms() {
        assert_eq!(compare(&[false; 4], &[], &[], &[false; 4]).unwrap(), 4);
        assert!(compare(&[], &[], &[], &[]).is_err());
        assert!(compare(&[true], &[], &[], &[false]).is_err());
        assert!(compare(&[false], &[], &[false], &[false]).is_err());
        assert!(compare(&[false], &[], &[], &[]).is_err());
    }

    #[test]
    fn one_corruption_cannot_certify_a_sparse_result() {
        let full = [false, true, false, true, true, false];
        let sent = [1, 3, 4];
        let screened = [true; 3];
        assert_eq!(compare(&full, &sent, &screened, &full).unwrap(), 3);
        for i in 0..full.len() {
            let mut flipped = full;
            flipped[i] = !flipped[i];
            assert!(compare(&flipped, &sent, &screened, &full).is_err());
            assert!(compare(&full, &sent, &screened, &flipped).is_err());
        }
        for i in 0..sent.len() {
            let mut failed = screened;
            failed[i] = false;
            assert!(compare(&full, &sent, &failed, &full).is_err());
        }
        for wrong in [
            [1, 1, 4],
            [3, 1, 4],
            [1, 2, 4],
            [1, 3, 6],
            [1, 3, usize::MAX],
        ] {
            assert!(compare(&full, &wrong, &screened, &full).is_err());
        }
        assert!(compare(&full, &sent[..2], &screened[..2], &full).is_err());
        assert!(compare(&full, &sent, &screened[..2], &full).is_err());
        assert!(compare(&full, &sent, &[true; 4], &full).is_err());
        assert!(compare(&full, &sent, &screened, &full[..5]).is_err());
        assert!(compare(&full[..5], &sent, &screened, &full).is_err());
    }
}
