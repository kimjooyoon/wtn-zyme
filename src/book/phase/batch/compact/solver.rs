use super::{R, Value, json, runs, sweep};
use std::cmp::Reverse;

type Row = (usize, usize);
const _: () = assert!(sweep::MAX_ROWS * 14 + 32 < u16::MAX as usize);

fn digits(n: usize) -> u16 {
    (1 + n.checked_ilog10().unwrap_or(0)) as u16
}

#[derive(Clone, Copy, Default)]
struct Score {
    bytes: u16,
    groups: u16,
}

impl Score {
    fn push(self, (at, width): Row, step: i32, n: usize) -> Self {
        let tail = if n == 1 {
            0
        } else {
            2 + digits(step.unsigned_abs() as usize) + u16::from(step < 0) + digits(n)
        };
        Self {
            bytes: self.bytes + 4 + digits(at) + digits(width) + tail,
            groups: self.groups + 1,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Active {
    start: Row,
    step: i32,
    len: usize,
    before: Score,
    after_first: Score,
}

pub(super) struct Plan<const N: usize> {
    pub bytes: usize,
    pub groups: usize,
    cuts: [u16; N],
}

impl<const N: usize> Plan<N> {
    pub fn solve(rows: impl Iterator<Item = Row>) -> Self {
        let mut cuts = [0u16; N];
        let mut best = Score {
            bytes: 1,
            groups: 0,
        };
        let mut before = best;
        let mut prev = (0, 0);
        let mut run = Active::default();
        let mut size = 0;
        for (i, row) in rows.enumerate() {
            let step = row.0 as i32 - prev.0 as i32;
            if row.1 != prev.1 {
                run.len = 0
            } else if run.len >= 2 && step == run.step {
                run.len += 1
            } else {
                run = Active {
                    start: prev,
                    step,
                    len: 2,
                    before,
                    after_first: best,
                }
            }
            let mut choice = (best.push(row, 0, 1), 1);
            let mut offer = |base: Score, start: Row, n: usize| {
                let score = base.push(start, run.step, n);
                if (score.bytes, score.groups, Reverse(n))
                    < (choice.0.bytes, choice.0.groups, Reverse(choice.1))
                {
                    choice = (score, n)
                }
            };
            if run.len >= 2 {
                offer(run.before, run.start, run.len);
                if run.len >= 3 {
                    let second = (run.start.0 as i32 + step) as usize;
                    offer(run.after_first, (second, row.1), run.len - 1);
                }
            }
            before = best;
            (best, cuts[i]) = (choice.0, choice.1 as u16);
            prev = row;
            size = i + 1;
        }
        while size > 0 {
            let n = cuts[size - 1];
            size -= n as usize;
            cuts[size] = n;
        }
        Self {
            bytes: best.bytes as usize,
            groups: best.groups as usize,
            cuts,
        }
    }

    pub fn emit(&self, mut rows: impl Iterator<Item = Row>) -> R<Value> {
        let mut output = Vec::with_capacity(self.groups);
        let mut pos = 0;
        while let Some((a, width)) = rows.next() {
            let n = *self.cuts.get(pos).ok_or((31, pos))? as usize;
            output.push(if n == 1 {
                json!([a, width])
            } else {
                let (last, _) = rows
                    .nth(n.checked_sub(2).ok_or((31, pos))?)
                    .ok_or((31, pos))?;
                let d = (last as i32 - a as i32) / (n as i32 - 1);
                json!([a, width, d, n])
            });
            pos += n;
        }
        if output.len() != self.groups {
            return Err((31, 0));
        }
        Ok(Value::Array(output))
    }
}

pub(super) const SHORT: usize = 64;

#[inline(never)]
fn bounded<const N: usize>(tape: &runs::Tape<'_>, limit: u64) -> R<(usize, usize, Option<Value>)> {
    let plan = Plan::<N>::solve(tape.ranges());
    let output = if plan.bytes as u64 <= limit {
        Some(plan.emit(tape.ranges())?)
    } else {
        None
    };
    Ok((plan.groups, plan.bytes, output))
}

pub(super) fn minimize(tape: &runs::Tape<'_>, limit: u64) -> R<(usize, usize, Option<Value>)> {
    if tape.count <= SHORT {
        bounded::<SHORT>(tape, limit)
    } else {
        bounded::<{ sweep::MAX_ROWS }>(tape, limit)
    }
}
