use super::{LANES, Run, Storage, Tape};
use crate::book::phase::batch::{
    self, Batch, HEAD, R, Selection, Value, WIDTH, json, runs, sweep, words,
};

const GROUPS: usize = LANES / 2;

#[derive(Default)]
struct Coverage {
    ids: usize,
    parts: usize,
    outer: usize,
    words: usize,
}

impl Coverage {
    fn close(&mut self, (lo, hi): (usize, usize)) {
        self.ids += hi - lo;
        self.parts += 1;
        self.words += words(lo, hi);
        self.outer += usize::from(lo % 64 != 0) + usize::from(hi % 64 != 0);
    }
}

impl Run {
    fn span(self) -> (usize, usize) {
        (
            self.first.min(self.last()) as usize,
            self.first.max(self.last()) as usize + usize::from(self.width),
        )
    }

    fn reads(self) -> usize {
        let n = usize::from(self.n);
        let step = self.step.unsigned_abs() as usize;
        let first = self.span().0;
        let period = 64usize >> step.trailing_zeros().min(6);
        let mut sum = 0;
        let mut extra = 0;
        for i in 0..n.min(period) {
            let lo = first + step * i;
            let w = words(lo, lo + usize::from(self.width));
            sum += w;
            if i < n % period {
                extra += w
            }
        }
        n / period * sum + extra
    }
}

impl Tape<'_> {
    pub(in crate::book::phase::batch) fn affine(self) -> Option<[i32; 4]> {
        if self.groups != 1 {
            return None;
        }
        let r = self.blocks().next()?;
        (r.step != 0 && r.n >= 3).then_some([r.first, i32::from(r.width), r.step, i32::from(r.n)])
    }
    fn coverage(self) -> Option<Coverage> {
        if !self.streaming() {
            return None;
        }
        let mut spans = [(0, 0); GROUPS];
        for (slot, r) in spans.iter_mut().zip(self.blocks()) {
            if r.step.unsigned_abs() > u32::from(r.width) {
                return None;
            }
            *slot = r.span();
        }
        let spans = &mut spans[..self.groups];
        spans.sort_unstable();
        let mut open = spans[0];
        let mut result = Coverage::default();
        for &(lo, hi) in &spans[1..] {
            if lo > open.1 {
                result.close(open);
                open = (lo, hi);
            } else {
                open.1 = open.1.max(hi);
            }
        }
        result.close(open);
        Some(result)
    }

    fn prices(self, plan: &Batch<'_>) -> [usize; 5] {
        if let Some(priced) = plan.cost {
            return priced;
        }
        let Some(covered) = self.coverage() else {
            return plan.cost();
        };
        let mut lanes = [(0u32, 0u32, 0u32); LANES];
        let mut direct = 0;
        for (pair, r) in lanes.as_chunks_mut::<2>().0.iter_mut().zip(self.blocks()) {
            direct += r.reads();
            let (left, right) = r.span();
            let width = u32::from(r.width);
            let step = r.step.unsigned_abs().max(1);
            pair[0] = (left as u32, right as u32 - width, step);
            pair[1] = (left as u32 + width, right as u32, step);
        }
        let active = &mut lanes[..2 * self.groups];
        let mut distinct = 0usize;
        let mut odd = 0usize;
        while let Some(first) = active
            .iter()
            .filter(|(at, last, _)| at <= last)
            .map(|l| l.0)
            .min()
        {
            let base = first & !4095;
            let mut tile = [0u64; 64];
            for (at, last, step) in &mut *active {
                while *at <= *last && *at < base + 4096 {
                    let k = *at - base;
                    let word = &mut tile[(k / 64) as usize];
                    let mask = 1u64 << (k % 64);
                    let new = usize::from(*word & mask == 0);
                    distinct += new;
                    odd += new * usize::from(k % 64 != 0);
                    *word |= mask;
                    *at += *step;
                }
            }
        }
        let segmented = covered.words + odd - covered.outer;
        [
            direct,
            segmented.min(direct),
            plan.positions,
            covered.ids,
            distinct - covered.parts,
        ]
    }
}

impl Batch<'_> {
    pub(in crate::book::phase::batch) fn receipt_cost(&self) -> [usize; 5] {
        match self.storage {
            Storage::Packed(t) => t.prices(self),
            Storage::Frame(_) => self.cost(),
        }
    }
    pub(in crate::book) fn lookups(&self) -> usize {
        if let Some(cost) = self.cost {
            return cost[3];
        }
        if let Storage::Packed(t) = self.storage
            && let Some(c) = t.coverage()
        {
            return c.ids;
        }
        self.cost()[3]
    }
}

pub(in crate::book) fn compile(pin: &Value, input: &Value, cap: &Value) -> R<Value> {
    let (rev, rows, limit) = batch::preflight(pin, input, cap)?;
    if rows.len() > GROUPS {
        return runs::compile(pin, input, cap);
    }
    let tokens = runs::directory(input)?;
    let mut t = Tape::program(&tokens)?;
    t.limit = limit;
    if !t.streaming() || tokens.len() >= t.count * WIDTH {
        if !batch::compact::patch::typed(input) {
            return runs::compile(pin, input, cap);
        }
        let mut bytes = Vec::with_capacity(HEAD + tokens.len());
        let tag = if tokens.len() == t.count * WIDTH {
            t.original(&rev, |chunk| bytes.extend_from_slice(chunk));
            batch::seal(&bytes)
        } else {
            bytes.extend([runs::OP, 1]);
            bytes.extend(rev);
            bytes.extend(limit.to_le_bytes());
            bytes.extend_from_slice(&tokens);
            runs::seal(&bytes)
        };
        let b = t.batch(rev)?;
        return Ok(runs::quote(
            &bytes,
            tag,
            t.count,
            b.bounds(),
            b.cost(),
            limit,
        ));
    }
    let plan = t.bounded(rev, limit as usize);
    let cost = t.prices(&plan);
    if let Some(Selection::Slide(bytes, s, spec, price)) =
        batch::slide(rev, plan.affine(), limit, cost)?
    {
        return Ok(sweep::reply(&json!(spec), &bytes, &s, price));
    }
    let mut frame = [0; HEAD + GROUPS * 8];
    let bytes = &mut frame[..HEAD + tokens.len()];
    bytes[..2].copy_from_slice(&[runs::OP, 1]);
    bytes[2..34].copy_from_slice(&rev);
    bytes[34..HEAD].copy_from_slice(&limit.to_le_bytes());
    bytes[HEAD..].copy_from_slice(&tokens);
    Ok(runs::quote(
        bytes,
        runs::seal(bytes),
        t.count,
        plan.bounds,
        cost,
        limit,
    ))
}

#[cfg(test)]
mod tests;
