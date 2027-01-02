use super::*;

pub(crate) const NEVER: u8 = LIMIT as u8 + 1;
pub(crate) const READ: u8 = NEVER + 1;
pub(crate) const LOST: u8 = 128;

pub struct Program {
    words: [[u8; 3]; LIMIT],
    len: u8,
    max: u8,
}

impl Trace {
    fn guard(&self, target: usize) -> u8 {
        let [nh, nr, _, _, prev, prior, parent] = self.points[target];
        let [h, r, state, head, ..] = self.points[prev as usize];
        if prev != 0
            && prior == state
            && parent == head
            && crate::checkpoint::folded::advance(&[h, r, nh, nr]) == 1
        {
            prev as u8
        } else {
            NEVER
        }
    }

    pub(crate) fn instructions(
        &self,
    ) -> impl DoubleEndedIterator<Item = [u8; 2]> + ExactSizeIterator {
        self.events().iter().map(|&[op, id, lost]| {
            let guard = match op {
                0 => 0,
                1 => READ,
                _ => self.guard(id as usize),
            };
            [guard, id as u8 | ((lost as u8) << 7)]
        })
    }

    pub fn program(&self) -> Program {
        let mut words = [[0; 3]; LIMIT];
        for (i, [guard, target]) in self.instructions().enumerate().rev() {
            let mut span = 1;
            if target < LOST && i + 1 < self.len {
                let [g, t, n] = words[i + 1];
                if (guard == READ && g == READ && t == target)
                    || (guard != READ && g == target && t < LOST)
                {
                    span += n;
                }
            }
            words[i] = [guard, target, span];
        }
        Program {
            words,
            len: self.len as u8,
            max: self.max as u8,
        }
    }

    pub(super) fn pair(&self, right: &Value) -> R<Value> {
        let other = right.as_u64().filter(|id| *id <= self.max).ok_or((27, 0))?;
        let program = self.program();
        let left = program.replay(self.start)?;
        let right = program.replay(other)?;
        let difference = left.0.iter().zip(right.0.iter()).position(|(a, b)| a != b);
        Ok(
            json!({"starts":[self.start,other],"codes":[self.codes(&left)?,self.codes(&right)?],
            "first_code":difference,"stored":[left.1,right.1],"unknown":[left.2,right.2],
            "scope":"synthetic","current":null,"verified":false,"retry":false}),
        )
    }
}

impl Program {
    pub fn replay(&self, initial: u64) -> R<Transcript> {
        if initial > u64::from(self.max) {
            return Err((27, 0));
        }
        let mut stored = initial as u8;
        let mut codes = [0; LIMIT];
        let mut i = 0;
        while i < self.len as usize {
            let [guard, target, span] = self.words[i];
            let end = i + span as usize;
            if guard == READ {
                let code = if stored == 0 {
                    b'1'
                } else if stored == target {
                    b'6'
                } else {
                    b'3'
                };
                codes[i..end].fill(code);
            } else if target >= LOST {
                if guard != stored {
                    return Err((27, i));
                }
                codes[i] = b'?';
                return Ok((
                    codes,
                    None,
                    Some([i as u64, stored.into(), (target ^ LOST).into()]),
                ));
            } else if stored == guard {
                codes[i..end].fill(b'7');
                if guard == 0 {
                    codes[i] = b'5';
                }
                stored = self.words[end - 1][1];
            } else {
                codes[i] = if guard == 0 {
                    b'2'
                } else if stored == 0 {
                    b'1'
                } else {
                    b'4'
                };
                i += 1;
                continue;
            }
            i = end;
        }
        Ok((codes, Some(stored.into()), None))
    }
}
