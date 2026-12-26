use super::Purse;

#[derive(Clone)]
pub(super) enum Page<const N: usize> {
    Empty,
    Short(Box<[[u16; 2]; N]>),
    Medium(Box<[[u32; 2]; N]>),
    Full(Box<[Purse; N]>),
}

impl<const N: usize> Page<N> {
    pub(super) fn get(&self, i: usize) -> Purse {
        match self {
            Self::Empty => [0, 0],
            Self::Short(v) => v[i].map(u64::from),
            Self::Medium(v) => v[i].map(u64::from),
            Self::Full(v) => v[i],
        }
    }
    pub(super) fn bytes(&self) -> usize {
        match self {
            Self::Empty => 0,
            Self::Short(_) => 4 * N,
            Self::Medium(_) => 8 * N,
            Self::Full(_) => 16 * N,
        }
    }
    pub(super) fn set(&mut self, i: usize, p: Purse) {
        let top = p[0].max(p[1]);
        match self {
            Self::Short(v) if top <= u16::MAX as u64 => v[i] = p.map(|x| x as u16),
            Self::Medium(v) if top <= u32::MAX as u64 => v[i] = p.map(|x| x as u32),
            Self::Full(v) => v[i] = p,
            _ => {
                *self = if top <= u16::MAX as u64 {
                    let mut v = Box::new([[0; 2]; N]);
                    v[i] = p.map(|x| x as u16);
                    Self::Short(v)
                } else if top <= u32::MAX as u64 {
                    let mut v = Box::new(std::array::from_fn(|j| self.get(j).map(|x| x as u32)));
                    v[i] = p.map(|x| x as u32);
                    Self::Medium(v)
                } else {
                    let mut v = Box::new(std::array::from_fn(|j| self.get(j)));
                    v[i] = p;
                    Self::Full(v)
                }
            }
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct Balances<const N: usize>(Vec<Page<N>>);
impl<const N: usize> Balances<N> {
    pub(super) fn get(&self, who: usize) -> Purse {
        self.0.get(who / N).map_or([0, 0], |p| p.get(who % N))
    }
    pub(super) fn put(&mut self, who: usize, p: Purse) {
        let page = who / N;
        if page >= self.0.len() {
            if page >= self.0.capacity() {
                let grow = (self.0.capacity() * 2)
                    .max(page + 1)
                    .min(65536usize.div_ceil(N));
                self.0.reserve_exact(grow - self.0.len())
            }
            self.0.resize_with(page + 1, || Page::Empty)
        }
        self.0[page].set(who % N, p)
    }
    pub(super) fn bytes(&self) -> usize {
        self.0.capacity() * std::mem::size_of::<Page<N>>()
            + self.0.iter().map(Page::bytes).sum::<usize>()
    }
}
