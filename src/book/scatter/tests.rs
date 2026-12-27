use super::*;

fn frame(q: &[Query]) -> Vec<u8> {
    encode(&[23; 32], q.iter().copied().map(Ok)).unwrap()
}

#[test]
fn every_alphabet_round_trips_in_first_use_order() {
    for k in 1..=KEYS {
        let rows = (0..k)
            .map(|i| {
                let n = i as u16 * 257;
                (n, (i % 3 != 0).then_some(65535 - n))
            })
            .collect::<Vec<_>>();
        let mut input = rows.clone();
        for i in 0..513 {
            input.push(rows[(i * i + 19 * i + 111) % k]);
        }
        let bytes = frame(&input);
        assert_eq!(extent(*bytes.first_chunk().unwrap()), bytes.len());
        let map = Map::open(&bytes, &seal(&bytes)).unwrap();
        assert_eq!(map.revision(), &[23; 32]);
        assert!(map.keys().eq(rows));
        assert!(map.queries().eq(input));
        assert_eq!(frame(&map.queries().collect::<Vec<_>>()), bytes);
    }
}

#[test]
fn last_slot_is_checked_and_no_unused_alias_is_allowed() {
    let f = frame(&[(1, None), (1, Some(0)), (2, Some(65535)), (1, None)]);
    let verify = |b: &[u8]| assert!(Map::open(b, &seal(b)).is_err());
    for i in 0..f.len() {
        verify(&f[..i]);
    }
    let mut trailing = f.clone();
    trailing.push(1);
    verify(&trailing);
    for (pos, value) in [
        (0, 77),
        (1, 0),
        (2, 1),
        (4, 3),
        (HEADER + 2, 2),
        (HEADER + 3, 1),
        (HEADER + WIDTH + 2, 0),
        (f.len() - 4, 1),
        (f.len() - 2, 1),
        (f.len() - 1, 3),
    ] {
        let mut bad = f.clone();
        bad[pos] = value;
        verify(&bad);
    }
    for i in 0..f.len() {
        let mut bad = f.clone();
        bad[i] ^= 1;
        assert!(Map::open(&bad, &seal(&f)).is_err());
    }
}

#[test]
fn full_width_and_out_of_domain_inputs() {
    let q = (0..MAX_EVENTS)
        .map(|i| ((i % KEYS) as u16, None))
        .collect::<Vec<_>>();
    let b = frame(&q);
    assert_eq!(b.len(), MAX_BYTES);
    assert_eq!(extent([TAG, 1, 255, 255, 255]), MAX_BYTES);
    assert!(Map::open(&b, &seal(&b)).unwrap().queries().eq(q));
    assert_eq!(
        encode(&[0; 32], (0u16..257).map(|i| Ok((i, None)))),
        Err((4, 256))
    );
    for len in [0, MAX_EVENTS + 1] {
        assert_eq!(
            encode(&[0; 32], (0..len).map(|_| Ok((0, None)))),
            Err((4, 3))
        );
    }
    let bad = json!([[0], [65535], [3, 65536]]);
    assert_eq!(
        compile(&json!("0".repeat(64)), &bad, &json!(0)),
        Err((27, 2))
    );
}
