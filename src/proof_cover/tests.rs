use super::*;

#[test]
fn every_small_mask_family_matches_independent_exhaustive_minimum() {
    for words in 1u16..(1 << 15) {
        let set = (1u16..16)
            .filter(|x| words & (1 << (x - 1)) != 0)
            .collect::<Vec<_>>();
        let answer = minimum(4, set.iter().copied());
        let oracle = (1u16..16)
            .filter(|x| set.iter().all(|v| x & v != 0))
            .min_by_key(|v| (v.count_ones(), *v))
            .unwrap();
        assert_eq!(answer, oracle)
    }
    assert_eq!(minimum(16, [0x8000, 0x8001, 0x7fff].into_iter()), 0x8001);
}
