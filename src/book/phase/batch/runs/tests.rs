use super::*;
use crate::book::phase::{PhaseBook, batch};
use serde_json::json;

#[test]
fn historical_aliases_use_the_existing_same_selector_marker() {
    use crate::book::fused::history::History;
    let (a, b) = plan(json!([[1, 4, 0, 7]]), 384 * 7);
    let selector = |v: &[u8]| [&v[..1], &v[34..]].concat();
    for (first, next) in [(&a, &b), (&b, &a)] {
        let mut req = vec![120, 1, 2, 0];
        for (at, wire) in [first, next].into_iter().enumerate() {
            let bytes = selector(wire);
            req.extend((at as u32).to_le_bytes());
            req.extend(1u32.to_le_bytes());
            req.extend((bytes.len() as u16).to_le_bytes());
            req.extend(bytes);
        }
        assert_eq!(History::open(&req, &[0; 32]).err(), Some((27, 1)));
        req.truncate(req.len() - selector(next).len() - 2);
        req.extend([0, 0]);
        assert_eq!(
            History::open(&req, &[0; 32]).unwrap().window_positions(),
            Some(56)
        );
    }
}

fn plan(rows: Value, limit: usize) -> (Vec<u8>, Vec<u8>) {
    let pin = json!("a5".repeat(32));
    let cap = json!(limit);
    let legacy = batch::compile(&pin, &rows, &cap).unwrap();
    let compact = compile(&pin, &rows, &cap).unwrap();
    if compact[1] != OP {
        assert_eq!(compact, legacy);
    } else {
        assert_eq!(legacy[1], 127);
        assert_eq!(legacy[2], compact[2]);
        assert_ne!(legacy[4], compact[4]);
        assert!(compact[3].as_u64() < legacy[3].as_u64());
    }
    [legacy, compact]
        .map(|v| hex::decode(v[5].as_str().unwrap()).unwrap())
        .into()
}

#[test]
fn chosen_runs_restore_exact_legacy_bytes_and_order() {
    for row in [
        json!([[3, 4], [2, 4]]),
        json!([[11, 2], [1, 9], [30, 10]]),
        json!([[15, 1, 3, 6]]),
    ] {
        let (base, chosen) = plan(row, 4096);
        assert_eq!(base, chosen);
    }
    for rows in [
        json!([[0, 1, 32767, 3], [65535, 1, -32767, 3], [4, 1]]),
        json!([[65535, 1, 0, 1024]]),
        json!([
            [17, 2],
            [16, 2],
            [15, 2],
            [14, 2],
            [14, 2],
            [14, 2],
            [14, 2]
        ]),
        json!([[65534, 2], [1, 32768, 0, 3], [7, 3], [5, 7, 1, 21]]),
    ] {
        let (legacy, encoded) = plan(rows, sweep::MAX_REPLY);
        let mut buf = vec![0; MAX_FRAME];
        let b = open(&encoded, &seal(&encoded), &mut buf).unwrap();
        let original = Batch::open(&legacy, &batch::seal(&legacy)).unwrap();
        assert_eq!(b.frame, legacy);
        assert_eq!(b.cost(), original.cost());
        assert_eq!(b.bounds(), original.bounds());
        assert_eq!(b.revision(), [0xa5; 32]);
        assert_eq!(pack(b.frame).unwrap(), encoded);
        let lookup = |id: u16| (id % 7 == 2).then_some("cancelled");
        assert_eq!(b.snapshot(7, lookup), original.snapshot(7, lookup));
        assert!(open(&encoded, &batch::seal(&legacy), &mut buf).is_err());
        for i in 0..encoded.len() {
            assert!(open(&encoded[..i], &seal(&encoded), &mut buf).is_err());
            if let Ok(plan) = open(&encoded[..i], &seal(&encoded[..i]), &mut buf) {
                assert!(plan.rows() < (legacy.len() - HEAD) / 4);
                assert_eq!(pack(plan.frame).unwrap(), &encoded[..i]);
            }
        }
    }
}

#[test]
fn exhaustive_small_programs_match_independent_minimum_and_unique_decoding() {
    for mut key in 0..4usize.pow(7) {
        let mut raw = vec![];
        let alphabet = [[0, 1], [1, 1], [2, 1], [2, 2]];
        let rows = std::array::from_fn::<_, 7, _>(|_| {
            let pair = alphabet[key % 4];
            key /= 4;
            raw.extend([pair[0] as u8, 0, pair[1] as u8, 0]);
            pair
        });
        let mut best = [0; 8];
        for end in 1..=7 {
            best[end] = best[end - 1] + 4;
            for start in 0..end.saturating_sub(2) {
                if rows[start..end].windows(3).all(|r| {
                    r[0][1] == r[1][1] && r[1][1] == r[2][1] && r[0][0] + r[2][0] == 2 * r[1][0]
                }) {
                    best[end] = best[end].min(best[start] + 8);
                }
            }
        }
        let mut packed = vec![0, 1, 0, 0];
        packed.extend(encode(&raw));
        assert_eq!(packed.len(), best[7] + 4);
        if best[7] < raw.len() {
            let mut buf = Vec::new();
            restore(&[0; 32], &packed, &mut buf).unwrap();
            assert_eq!(buf[HEAD..], raw);
        }
    }
}

#[test]
fn repeats_serialize_once_without_lowering_logical_cost_or_partial_results() {
    let range = json!([[32768, 32768, 0, 1024]]);
    let line = b"{\"counts\":{\"missing\":32768},\"day\":0}\n";
    let need = line.len() * 1024;
    for cap in [1, line.len(), need - 1, need] {
        let (base, bytes) = plan(range.clone(), cap);
        assert_eq!(base.len(), MAX_FRAME);
        assert_eq!(bytes.len(), 46);
        let mut buf = vec![];
        let b = open(&bytes, &seal(&bytes), &mut buf).unwrap();
        assert_eq!(b.edges.capacity(), 0);
        assert_eq!(b.cost(), [524288, 512, 33554432, 32768, 1]);
        let mut scanned = 0;
        let observed = b.snapshot(0, |_| {
            scanned += 1;
            None
        });
        assert_eq!(scanned, 32768);
        let expected = if cap < need {
            Err((4, cap / line.len()))
        } else {
            Ok(line.repeat(1024))
        };
        assert_eq!(observed, expected);
        assert_eq!(b.indexed(&PhaseBook::default()), expected);
    }
}

#[test]
fn refuse_noncanonical_aliases_counts_and_ranges_before_read() {
    let (_, frame) = plan(json!([[1, 8, 0, 6]]), 512);
    let reject = |input: &[u8]| assert!(open(input, &seal(input), &mut vec![]).is_err());
    for (i, w) in [
        (38, 65535u16),
        (42, 65535),
        (42, 32768),
        (44, 0),
        (44, 1),
        (44, 2),
        (44, 1025),
        (44, 65535),
    ] {
        let mut invalid = frame.clone();
        invalid[i..i + 2].copy_from_slice(&w.to_le_bytes());
        reject(&invalid);
    }
    let mut split = frame.clone();
    split[44] = 3;
    split.extend_from_within(HEAD..);
    reject(&split);
    let mut raw = frame[..HEAD].to_vec();
    raw.extend([1u8, 0, 7, 0].repeat(6));
    reject(&raw);
    let mut extra = frame;
    extra.extend([1, 0, 7, 0]);
    reject(&extra);
}
