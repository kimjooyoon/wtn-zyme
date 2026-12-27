use super::super::corpus;
use std::collections::BTreeMap;
use std::io::Write;

fn shuffle<T>(rows: &mut [T], mut state: u64) {
    for i in (1..rows.len()).rev() {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        rows.swap(i, (state >> 32) as usize % (i + 1));
    }
}

pub(super) fn make(rounds: usize, salt: u16) -> Option<[Vec<u8>; 3]> {
    let [ledger, queries, answers] = corpus::make(rounds, salt)?;
    let n = rounds.checked_mul(6)?;
    if ledger.is_empty() || !(2..usize::from(u16::MAX)).contains(&n) {
        return None;
    }
    let mut requests = queries.split_inclusive(|&b| b == b'\n');
    let mut replies = answers.split_inclusive(|&b| b == b'\n');
    let mut counts = BTreeMap::new();
    let mut rows = Vec::with_capacity(n);
    for ordinal in 1..=n {
        let request = requests.next()?.strip_suffix(b"\n")?;
        let reply = replies.next().filter(|r| r.ends_with(b"\n"))?;
        let seen = counts.entry(request).or_insert(0usize);
        let bits = (ordinal as u16).reverse_bits();
        let cursor =
            (!seen.is_multiple_of(4)).then_some(if salt.is_multiple_of(2) { bits } else { !bits });
        *seen += 1;
        rows.push((request, reply, cursor));
    }
    if requests.next().is_some() || replies.next().is_some() {
        return None;
    }
    let mut absent = rows
        .iter()
        .enumerate()
        .filter_map(|(i, row)| (row.0 == b"balance a65535").then_some(i));
    let first = absent.next()?;
    let second = absent.next().unwrap_or((first + 1) % n);
    rows[first].2 = Some(0);
    rows[second].2 = Some(u16::MAX);
    shuffle(&mut rows, (u64::from(salt) << 32) | rounds as u64);

    let mut reads = Vec::with_capacity(queries.len() + 7 * n);
    let mut expected = Vec::with_capacity(answers.len());
    for (request, reply, cursor) in rows {
        reads.extend_from_slice(request);
        if let Some(c) = cursor {
            write!(reads, " c{c}").ok()?;
        }
        reads.push(b'\n');
        expected.extend_from_slice(reply);
    }
    Some([ledger, reads, expected])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn shuffled_pairs_keep_exact_bytes_and_unique_cursors() {
        let mut interiors = BTreeSet::new();
        for salt in [0, 97] {
            let original = corpus::make(69, salt).unwrap();
            let shuffled = make(69, salt).unwrap();
            assert_eq!(shuffled, make(69, salt).unwrap());
            let [ledger, reads, replies] = &shuffled;
            assert_eq!(ledger, &original[0]);
            assert_ne!(replies, &original[2]);
            assert!(reads.ends_with(b"\n") && replies.ends_with(b"\n"));
            let mut want: Vec<_> = std::str::from_utf8(&original[1])
                .unwrap()
                .lines()
                .zip(original[2].split_inclusive(|&b| b == b'\n'))
                .collect();
            let mut got = Vec::new();
            let mut answers = replies.split_inclusive(|&b| b == b'\n');
            let mut absent = BTreeSet::new();
            let mut cursors = BTreeSet::new();
            for line in std::str::from_utf8(reads).unwrap().lines() {
                let (request, cursor) = match line.split_once(" c") {
                    Some((q, s)) => {
                        let c = s.parse::<u16>().unwrap();
                        assert_eq!(s, c.to_string());
                        assert!(cursors.insert(c));
                        if c != 0 && c != u16::MAX {
                            assert!(interiors.insert(c));
                        }
                        (q, Some(c))
                    }
                    None => (line, None),
                };
                if request == "balance a65535" {
                    absent.insert(cursor);
                }
                got.push((request, answers.next().unwrap()));
            }
            assert!(answers.next().is_none());
            assert_eq!(got.len(), 69 * 6);
            assert!(cursors.len() > got.len() / 2);
            for form in [None, Some(0), Some(u16::MAX)] {
                assert!(absent.contains(&form));
            }
            for period in 1..=256 {
                assert!(got.iter().zip(&got[period..]).any(|(a, b)| a.0 != b.0));
            }
            want.sort_unstable();
            got.sort_unstable();
            assert_eq!(got, want);
        }
    }

    #[test]
    fn smallest_batch_and_rejected_bounds() {
        for rounds in [0, 8193, usize::MAX] {
            assert!(make(rounds, 0).is_none());
        }
        let [_, queries, _] = make(1, u16::MAX).unwrap();
        let lines: Vec<_> = std::str::from_utf8(&queries).unwrap().lines().collect();
        assert_eq!(lines.len(), 6);
        assert!(lines.contains(&"balance a65535 c0"));
        assert!(lines.iter().any(|s| s.ends_with(" c65535")));
        assert!(lines.iter().any(|s| !s.contains(" c")));
    }
}
