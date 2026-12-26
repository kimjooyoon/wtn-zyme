use super::{Purse, Run, decode, encode};
use crate::book::balances::Page;

const LANES: usize = 64;
const LIMIT: usize = 65536 / LANES;
const INLINE: usize = 7;

#[derive(Clone)]
enum Bucket {
    Few { mask: u64, words: [u16; INLINE] },
    Packed(Box<[u16; LANES]>),
    Wide(Page<LANES>),
}

fn rank(mask: u64, bit: u64) -> usize {
    (mask & (bit - 1)).count_ones() as usize
}

impl Bucket {
    fn read(&self, key: usize) -> Purse {
        match self {
            Self::Few { mask, words } => {
                let bit = 1u64 << key;
                if mask & bit == 0 {
                    [0, 0]
                } else {
                    decode(words[rank(*mask, bit)])
                }
            }
            Self::Packed(v) => decode(v[key]),
            Self::Wide(page) => page.get(key),
        }
    }

    fn write(&mut self, key: usize, p: Purse) {
        if let Self::Wide(page) = self {
            return page.set(key, p);
        }
        let Some(word) = encode(p) else {
            return self.widen(key, p);
        };
        match self {
            Self::Few { mask, words } => {
                let bit = 1u64 << key;
                let at = rank(*mask, bit);
                if *mask & bit == 0 {
                    if word == 0 {
                        return;
                    }
                    if mask.count_ones() as usize == INLINE {
                        let mut all = Box::new([0; LANES]);
                        let mut rest = *mask;
                        for &w in words.iter() {
                            all[rest.trailing_zeros() as usize] = w;
                            rest &= rest - 1;
                        }
                        all[key] = word;
                        *self = Self::Packed(all);
                        return;
                    }
                    words.copy_within(at..INLINE - 1, at + 1);
                    *mask |= bit;
                }
                words[at] = word;
            }
            Self::Packed(v) => v[key] = word,
            Self::Wide(_) => unreachable!(),
        }
    }

    fn widen(&mut self, key: usize, p: Purse) {
        let mut page = Page::Empty;
        page.set(key, p);
        match self {
            Self::Few { mask, words } => {
                let mut rest = *mask;
                for &w in words.iter() {
                    if rest == 0 {
                        break;
                    }
                    let i = rest.trailing_zeros() as usize;
                    if i != key {
                        page.set(i, decode(w))
                    }
                    rest &= rest - 1;
                }
            }
            Self::Packed(v) => {
                for (i, &word) in v.iter().enumerate() {
                    if i != key && word != 0 {
                        page.set(i, decode(word))
                    }
                }
            }
            Self::Wide(_) => unreachable!(),
        }
        *self = Self::Wide(page);
    }

    fn bytes(&self) -> usize {
        match self {
            Self::Few { .. } => 0,
            Self::Packed(_) => 2 * LANES,
            Self::Wide(page) => page.bytes(),
        }
    }
}

#[derive(Clone)]
pub(in crate::book) struct Sparse {
    groups: Vec<Bucket>,
    keys: [u16; 2],
    tail: [Purse; 2],
}

impl Sparse {
    pub(super) fn from_run(r: &Run, who: u16, p: Purse) -> Self {
        let mut out = Self {
            groups: Vec::new(),
            keys: [who, r.recent],
            tail: [p, r.tail[(r.len - 1) & 1]],
        };
        for i in 0..r.len - 1 {
            let k = r.key(i);
            if k != who {
                out.store(k, r.at(i));
            }
        }
        out
    }

    pub(super) fn get(&self, who: u16) -> Purse {
        if who == self.keys[0] {
            self.tail[0]
        } else if who == self.keys[1] {
            self.tail[1]
        } else {
            self.groups
                .get(usize::from(who) / LANES)
                .map_or([0, 0], |page| page.read(usize::from(who) % LANES))
        }
    }

    pub(super) fn put(&mut self, who: u16, p: Purse) {
        if who == self.keys[0] {
            self.tail[0] = p;
        } else if who == self.keys[1] {
            self.tail[1] = p;
        } else {
            self.store(self.keys[1], self.tail[1]);
            self.keys = [who, self.keys[0]];
            self.tail = [p, self.tail[0]];
        }
    }

    fn store(&mut self, who: u16, p: Purse) {
        let i = usize::from(who) / LANES;
        if i >= self.groups.len() {
            if i >= self.groups.capacity() {
                self.groups.reserve_exact(
                    (2 * self.groups.capacity()).max(i + 1).min(LIMIT) - self.groups.len(),
                );
            }
            self.groups.resize_with(i + 1, || Bucket::Few {
                mask: 0,
                words: [0; INLINE],
            });
        }
        self.groups[i].write(usize::from(who) % LANES, p);
    }

    pub(super) fn bytes(&self) -> usize {
        self.groups.capacity() * size_of::<Bucket>()
            + self.groups.iter().map(Bucket::bytes).sum::<usize>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book::index::Index;

    #[test]
    fn insertion_rank_overwrite_and_promotion() {
        assert!(size_of::<Bucket>() <= 24);
        let order = [63, 0, 32, 7, 62, 31, 1, 40];
        for selection in 0u32..256 {
            let mut group = Bucket::Few {
                mask: 0,
                words: [0; INLINE],
            };
            let mut reference = [[0, 0]; LANES];
            for (i, &k) in order.iter().enumerate() {
                if (selection >> i) & 1 == 0 {
                    continue;
                }
                reference[k] = [i as u64 + 1, k as u64];
                group.write(k, reference[k]);
            }
            assert_eq!(group.bytes(), if selection == 255 { 128 } else { 0 });
            for k in 0..LANES {
                for p in [
                    [0, 0],
                    [31, 1023],
                    [1023, 31],
                    [32, 32],
                    [0, 65536],
                    [u64::MAX, 1],
                ] {
                    let mut g = group.clone();
                    g.write(k, p);
                    for (i, &prior) in reference.iter().enumerate() {
                        assert_eq!(g.read(i), if i == k { p } else { prior });
                    }
                }
            }
        }
    }

    #[test]
    fn eviction_revisit_and_page_isolation() {
        let mut index = Index::default();
        let mut model = vec![[0, 0]; 65536];
        for n in 0..=u16::MAX {
            let k = n.reverse_bits();
            let p = [u64::from(n % 31), u64::from(n % 1023) + 1];
            index.put(k, p);
            model[k as usize] = p;
            if n == 4095 {
                assert!(matches!(index, Index::Sparse(_)));
                assert!(index.footprint() <= 1024 * 24);
            }
        }
        let snapshot = index.clone();
        let original = model.clone();
        for (i, k) in [
            63, 0, 63, 64, 0, 64, 65535, 63, 1, 62, 4, 62, 2, 64, 3, 65535,
        ]
        .into_iter()
        .enumerate()
        {
            let p = match i {
                0 => [32, 32],
                4 => [0, 65536],
                8 => [u64::MAX, u64::MAX],
                9 => [0, 0],
                _ => [i as u64, 0],
            };
            index.put(k, p);
            model[k as usize] = p;
            for j in [0, 1, 2, 3, 62, 63, 64, 65535] {
                assert_eq!(index.get(j), model[j as usize]);
            }
        }
        for k in 0..=u16::MAX {
            assert_eq!(snapshot.get(k), original[k as usize]);
            assert_eq!(index.get(k), model[k as usize]);
        }
        assert_eq!(index.footprint(), snapshot.footprint() + 64 * (16 - 2));
    }
}
