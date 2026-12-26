use super::{Pages, Purse};

#[derive(Clone)]
pub(super) enum Index {
    Run(Run),
    Dense(Pages<[u32; 2], 0>),
}

impl Default for Index {
    fn default() -> Self {
        Self::Run(Run::default())
    }
}

#[derive(Clone, Default)]
pub(super) struct Run {
    pattern: Vec<u16>,
    tail: [Purse; 2],
    len: usize,
    start: u16,
    step: u16,
    factor: u16,
    shift: u8,
    recent: u16,
}

fn encode([x, y]: Purse) -> Option<u16> {
    if x < 32 && y < 1024 {
        Some(((x << 10) | y) as u16)
    } else if y < 32 && x < 1024 {
        Some((32768 | (y << 10) | x) as u16)
    } else {
        None
    }
}

fn decode(word: u16) -> Purse {
    let x = u64::from((word >> 10) & 31);
    let y = u64::from(word & 1023);
    if word < 32768 { [x, y] } else { [y, x] }
}

impl Run {
    fn key(&self, i: usize) -> u16 {
        self.start.wrapping_add(self.step.wrapping_mul(i as u16))
    }

    fn at(&self, i: usize) -> Purse {
        if i + 2 >= self.len {
            self.tail[i & 1]
        } else {
            decode(self.pattern[i % self.pattern.len()])
        }
    }

    fn rank(&self, who: u16) -> usize {
        who.wrapping_sub(self.start).wrapping_mul(self.factor) as usize >> self.shift
    }

    #[inline(always)]
    fn get(&self, who: u16) -> Purse {
        if self.recent == who && self.len > 0 {
            return self.tail[(self.len - 1) & 1];
        }
        if self.recent.wrapping_sub(self.step) == who && self.len > 1 {
            return self.tail[self.len & 1];
        }
        let i = self.rank(who);
        if i < self.len && self.key(i) == who {
            self.at(i)
        } else {
            [0, 0]
        }
    }

    fn seal(&mut self, word: u16) {
        let pos = self.len - 2;
        let period = self.pattern.len();
        if period != 0 {
            if self.pattern[pos % period] == word {
                return;
            }
            if period < pos {
                self.pattern.reserve(pos + 1 - period);
                for i in period..pos {
                    self.pattern.push(self.pattern[i % period]);
                }
            }
        }
        self.pattern.push(word);
    }

    #[inline(always)]
    fn put(&mut self, who: u16, purse: Purse) -> bool {
        let n = self.len;
        if who == self.recent && n > 0 {
            self.tail[(n - 1) & 1] = purse;
            return true;
        }
        if n == 0 {
            self.start = who;
        } else if n == 1 {
            self.step = who.wrapping_sub(self.start);
            self.shift = self.step.trailing_zeros() as u8;
            let odd = self.step >> self.shift;
            let mut scale = 1u16;
            for _ in 0..4 {
                scale = scale.wrapping_mul(2u16.wrapping_sub(scale.wrapping_mul(odd)));
            }
            self.factor = scale;
            if self.rank(who) != 1 {
                return false;
            }
        } else {
            if who == self.recent.wrapping_sub(self.step) {
                self.tail[n & 1] = purse;
                return true;
            }
            if who != self.key(n) || self.rank(who) != n {
                return false;
            }
            let Some(word) = encode(self.tail[n & 1]) else {
                return false;
            };
            self.seal(word);
        }
        self.tail[n & 1] = purse;
        self.recent = who;
        self.len += 1;
        true
    }
}

impl Index {
    pub(super) fn footprint(&self) -> usize {
        match self {
            Self::Run(r) => r.pattern.capacity() * 2,
            Self::Dense(d) => d.footprint(),
        }
    }

    #[inline(always)]
    pub(super) fn get<const N: usize>(&self, who: u16, wide: &Pages<Purse, N>) -> Purse {
        match self {
            Self::Run(r) => r.get(who),
            Self::Dense(d) => {
                let p = d.get(who as usize);
                if p == [u32::MAX; 2] {
                    wide.get(who as usize)
                } else {
                    p.map(u64::from)
                }
            }
        }
    }

    #[inline(always)]
    pub(super) fn put<const N: usize>(&mut self, who: u16, p: Purse, wide: &mut Pages<Purse, N>) {
        match self {
            Self::Run(r) => {
                if !r.put(who, p) {
                    self.spill(who, p, wide);
                }
            }
            Self::Dense(d) => Self::write(d, who as usize, p, wide),
        }
    }

    #[inline(always)]
    fn write<const N: usize>(
        table: &mut Pages<[u32; 2], 0>,
        key: usize,
        p: Purse,
        wide: &mut Pages<Purse, N>,
    ) {
        if p[0].max(p[1]) < u64::from(u32::MAX) {
            table.put(key, p.map(|x| x as u32));
        } else {
            table.put(key, [u32::MAX; 2]);
            wide.put(key, p);
        }
    }

    #[cold]
    fn spill<const N: usize>(&mut self, who: u16, p: Purse, wide: &mut Pages<Purse, N>) {
        let Self::Run(r) = self else { unreachable!() };
        let mut d = Pages::empty();
        for i in 0..r.len {
            Self::write(&mut d, r.key(i) as usize, r.at(i), wide);
        }
        Self::write(&mut d, who as usize, p, wide);
        *self = Self::Dense(d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_width_and_stride() {
        for x in 0..1024 {
            for y in 0..32 {
                for pair in [[x, y], [y, x]] {
                    assert_eq!(encode(pair).map(decode), Some(pair));
                }
            }
        }
        for p in [[32, 32], [1024, 0], [0, 1024], [u64::MAX, 1]] {
            assert_eq!(encode(p), None);
        }
        for step in 1..=u16::MAX {
            let mut run = Run::default();
            let start = step.wrapping_mul(17);
            assert_eq!(run.get(0), [0, 0]);
            assert!(run.put(start, [4, 6]));
            assert_eq!(run.get(start), [4, 6]);
            assert!(run.put(start.wrapping_add(step), [3, 2]));
            assert_eq!(run.recent, run.key(1));
            assert_eq!(run.recent.wrapping_sub(run.step), run.key(0));
            let limit = 65536 >> step.trailing_zeros();
            for i in [0, 1, limit / 2, limit - 1] {
                assert_eq!(run.rank(run.key(i)), i);
            }
            assert_eq!(run.key(limit), start);
            assert_eq!(run.get(start), [4, 6]);
            assert_eq!(run.get(start.wrapping_add(step)), [3, 2]);
        }
    }

    #[test]
    fn interrupted_period_wrap_and_old_writes() {
        for step in [1u16, 2, 3, 24, 5521, 32768, 65535] {
            let mut balances = Index::default();
            let mut wide = Pages::<Purse, 0>::empty();
            let mut reference = vec![[0, 0]; 65536];
            let key = |i: usize| 65531u16.wrapping_add(step.wrapping_mul(i as u16));
            let len = 65536 >> step.trailing_zeros();
            for i in 0..len {
                let p = if i == len / 2 {
                    [1023, 31]
                } else {
                    [(i % 5) as u64, (i % 7) as u64]
                };
                balances.put(key(i), p, &mut wide);
                reference[key(i) as usize] = p;
                assert_eq!(balances.get(key(i), &wide), p);
                if i > 0 {
                    assert_eq!(
                        balances.get(key(i - 1), &wide),
                        reference[key(i - 1) as usize]
                    );
                }
                if i > 0 && i % 991 == 0 {
                    balances.put(key(i - 1), [20, 1], &mut wide);
                    reference[key(i - 1) as usize] = [20, 1];
                }
            }
            assert!(matches!(balances, Index::Run(_)));
            for p in [[0, u64::MAX], [u32::MAX as u64, 0], [0, 0]] {
                for (i, &expected) in reference.iter().enumerate() {
                    assert_eq!(balances.get(i as u16, &wide), expected);
                }
                balances.put(key(0), p, &mut wide);
                reference[key(0) as usize] = p;
            }
            assert_eq!(balances.get(key(0), &wide), [0, 0]);
        }
    }
}
