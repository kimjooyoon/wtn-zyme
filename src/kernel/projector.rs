use super::{Kernel, Op, Plan, R};
mod certify;

pub struct Projector<'a>(Option<Kernel<'a>>);

impl Plan {
    pub fn projector(&self) -> R<Projector<'_>> {
        if certify::accept(self) {
            return Ok(Projector(None));
        }
        self.kernel().map(|k| Projector(Some(k)))
    }
}

impl Projector<'_> {
    pub fn fused(&self) -> bool {
        self.0.is_none()
    }

    pub fn batch(&mut self, input: &[u64], output: &mut [u64]) -> R<()> {
        if let Some(k) = &mut self.0 {
            return k.batch(input, output);
        }
        let (rows, rest) = input.as_chunks::<7>();
        if !rest.is_empty() || rows.len() != output.len() {
            return Err((25, input.len()));
        }
        groups(rows, output);
        Ok(())
    }
}

pub(crate) trait Word: Sized + Clone {
    type Flag: std::ops::BitAnd<Output = Self::Flag> + std::ops::BitOr<Output = Self::Flag>;
    fn same(self, other: Self) -> Self::Flag;
    fn live(self) -> Self::Flag;
    fn zero() -> Self;
    fn odd(self) -> Self::Flag;
    fn update(self, revision: Self) -> Self::Flag;
    fn advance(self, active: Self::Flag) -> Self;
    fn select(self, active: Self::Flag) -> Self;
}

impl Word for u64 {
    type Flag = bool;
    fn same(self, other: Self) -> bool {
        self == other
    }
    fn live(self) -> bool {
        self != 0
    }
    fn zero() -> Self {
        0
    }
    fn odd(self) -> bool {
        self & 1 == 1
    }
    fn update(self, r: Self) -> bool {
        self == 2 - (r & 1)
    }
    fn advance(self, active: bool) -> Self {
        self.checked_add(active as u64).unwrap_or(0)
    }
    fn select(self, active: bool) -> Self {
        if active { self } else { 0 }
    }
}

#[inline(always)]
pub(crate) fn project<T: Word>([action, a, b, rev, x, y, seen]: [T; 7]) -> T {
    let bound = a.clone().same(x) & b.clone().same(y) & rev.clone().same(seen);
    let live = a.live() & b.live() & rev.clone().live();
    let read = action.clone().same(T::zero()) & rev.clone().odd();
    let allowed = read | action.clone().update(rev.clone());
    rev.advance(action.live()).select(live & bound & allowed)
}

#[inline(never)]
fn groups(rows: &[[u64; 7]], output: &mut [u64]) {
    let (groups, tail) = rows.as_chunks::<4>();
    let (blocks, last) = output.as_chunks_mut::<4>();
    for (group, dst) in groups.iter().zip(blocks) {
        if group.iter().all(|row| row[3] != row[6]) {
            *dst = [0; 4];
        } else if group.iter().fold(0, |v, row| v | row[0]) == 0 {
            for (row, v) in group.iter().zip(dst) {
                let mut x = *row;
                x[0] = 0;
                *v = project(x);
            }
        } else {
            for (row, v) in group.iter().zip(dst) {
                *v = project(*row);
            }
        }
    }
    for (row, v) in tail.iter().zip(last) {
        *v = project(*row);
    }
}

#[cfg(test)]
mod tests;
