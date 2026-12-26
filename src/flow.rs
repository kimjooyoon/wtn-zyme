mod compare;
mod image;
mod program;
mod source;
use crate::{
    Op, Plan, R,
    book::{Book, Event, MAX_EVENTS, Receipt},
    library::{Bank, array, byte, hash},
    session::numbers,
};
use program::Program;
use serde_json::{Value, json};

pub struct Flow {
    width: usize,
    seed: Vec<u64>,
    mask: u8,
    view: u8,
    program: Program,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Outcome {
    pub state: Vec<u64>,
    pub last: Vec<u64>,
    pub emitted: usize,
    pub consumed: usize,
    pub memory: usize,
}
impl Flow {
    pub fn compile(spec: &Value) -> R<Self> {
        let bank = if spec[5][2].as_array().is_some_and(Vec::is_empty) {
            Bank::default()
        } else {
            Bank::standard()?
        };
        Self::execution(&bank, spec)
    }
    pub fn restore(key: &Value, package: &Value) -> R<Self> {
        let [_, _, _, _, _, pin, bundle] = array(package, 0)? else {
            return Err((27, 0));
        };
        if *key != hash(package) {
            return Err((31, 0));
        }
        let (bank, _) = Bank::default().verify(pin, bundle)?;
        Self::registered(&bank, key, package)
    }
    pub(super) fn registered(bank: &Bank, key: &Value, package: &Value) -> R<Self> {
        let [ver, width, seed, mask, view, _, bundle] = array(package, 0)? else {
            return Err((27, 0));
        };
        if *key != hash(package) {
            return Err((31, 0));
        }
        let (f, again) = Self::build(bank, &json!([ver, width, seed, mask, view, bundle[1]]))?;
        if again != *package {
            return Err((31, 0));
        }
        Ok(f)
    }
    fn shape(width: usize, count: usize, mask: u8, view: u8) -> bool {
        (1..=64).contains(&width)
            && count <= 64
            && view <= 3
            && (mask != 0 || view.is_multiple_of(2))
    }
    fn header(spec: &Value) -> R<(usize, Vec<u64>, u8, u8, &Value)> {
        let [v, width, seed, mask, view, job] = array(spec, 0)? else {
            return Err((27, 0));
        };
        let width = byte(width, 1)? as usize;
        let count = array(seed, 2)?.len();
        let mask = byte(mask, 3)?;
        let view = byte(view, 4)?;
        if v != 1 || !Self::shape(width, count, mask, view) {
            return Err((27, 0));
        }
        let seed = numbers(seed, count)?;
        Ok((width, seed, mask, view, job))
    }
    fn execution(bank: &Bank, spec: &Value) -> R<Self> {
        let (width, seed, mask, view, job) = Self::header(spec)?;
        let plan = match Self::small_plan(job) {
            Some(plan) => plan,
            None => bank.product(job)?.plan,
        };
        Self::lower(width, seed, mask, view, plan)
    }
    fn build(bank: &Bank, spec: &Value) -> R<(Self, Value)> {
        let (width, seed, mask, view, job) = Self::header(spec)?;
        let (plan, bundle) = bank.pack_plan(job)?;
        let packet = json!([1, width, seed, mask, view, bundle[1], bundle[2]]);
        Ok((Self::lower(width, seed, mask, view, plan)?, packet))
    }
    fn lower(width: usize, seed: Vec<u64>, mask: u8, view: u8, plan: Plan) -> R<Self> {
        let count = seed.len();
        let roots = &plan.graph.roots;
        let prefix = width + count;
        let feedback = if mask == 0 {
            0
        } else if view % 2 == 1 {
            8
        } else {
            11
        };
        if plan.effects() != 0
            || plan.arity() > prefix + feedback
            || roots[0][0] != 9
            || roots[1..].iter().any(|r| r[0] != 0)
            || (mask != 0 && roots.len() != count + 5)
            || (mask == 0 && !(count + 1..=count + 65).contains(&roots.len()))
        {
            return Err((26, 0));
        }
        let code = &plan.graph.code;
        let direct = width == 4
            && count == 0
            && mask != 0
            && code.len() == 5
            && matches!(code[roots[0][1]],Op(40|35,x,y) if x==u64::from(y))
            && roots[1..]
                .iter()
                .enumerate()
                .all(|(i, r)| code[r[1]] == Op(10, i as u64, 0));
        Ok(Self {
            width,
            seed,
            mask,
            view,
            program: Program::lower(plan, direct),
        })
    }
    pub fn view(&self) -> u8 {
        self.view
    }
    pub fn width(&self) -> usize {
        self.width
    }
    pub fn strategies(&self) -> Vec<u8> {
        if self.mask == 0 {
            return vec![0];
        }
        let mut ids = vec![0, 1, 2, 3];
        if self.view % 2 == 1 && self.mask & !12 == 0 {
            ids.push(4)
        }
        ids.extend([5, 6, 7]);
        ids
    }
    pub fn select(&self) -> u8 {
        if self.mask == 0 {
            0
        } else if self.view % 2 == 1 && self.mask & !12 == 0 {
            4
        } else {
            2
        }
    }
    pub fn execute<I, F, T: AsRef<[u64]>>(&self, variant: u8, rows: I, emit: F) -> R<Outcome>
    where
        I: IntoIterator<Item = R<T>>,
        F: FnMut(usize, Option<Event>, &[u64]) -> R<()>,
    {
        if !self.strategies().contains(&variant) {
            return Err((26, variant as usize));
        }
        match variant {
            0 => self.evaluate::<64, false, _, _, _>(rows, emit, false, false, None),
            1 => self.evaluate::<8, false, _, _, _>(rows, emit, true, false, None),
            2 => self.evaluate::<64, false, _, _, _>(rows, emit, true, false, None),
            3 => self.evaluate::<256, false, _, _, _>(rows, emit, true, false, None),
            4 if self.program.direct() => self.scan(
                rows,
                emit,
                0u64,
                |t, e| Ok(Self::credit(t, e)),
                std::mem::size_of_val,
            ),
            4 => self.evaluate::<64, false, _, _, _>(rows, emit, true, true, None),
            5 => self.evaluate::<0, false, _, _, _>(rows, emit, true, false, None),
            6 => self.evaluate::<64, true, _, _, _>(rows, emit, true, false, None),
            7 => self.evaluate::<0, true, _, _, _>(rows, emit, true, false, None),
            _ => Err((26, 0)),
        }
    }
    fn credit(total: &mut u64, [_, who, arg, n]: Event) -> [u64; 8] {
        let ok = who <= 65535 && arg == 0 && (1..=1_000_000_000).contains(&n);
        if ok {
            *total += n
        }
        [u64::from(ok), *total, *total, 0, 0, 0, 0, 1]
    }
    fn scan<I, F, T: AsRef<[u64]>, S, const W: usize>(
        &self,
        rows: I,
        mut emit: F,
        mut state: S,
        mut step: impl FnMut(&mut S, Event) -> R<[u64; W]>,
        footprint: impl FnOnce(&S) -> usize,
    ) -> R<Outcome>
    where
        I: IntoIterator<Item = R<T>>,
        F: FnMut(usize, Option<Event>, &[u64]) -> R<()>,
    {
        let mut consumed = 0;
        let mut last = [0; W];
        for (i, row) in rows.into_iter().enumerate() {
            if i >= MAX_EVENTS {
                return Err((4, i));
            }
            let event: Event = row?.as_ref().try_into().map_err(|_| (25, i))?;
            if event[0] > 7 || self.mask & (1 << event[0]) == 0 {
                return Err((26, i));
            }
            last = step(&mut state, event)?;
            if self.view < 2 {
                emit(i, Some(event), &last)?
            }
            consumed += 1
        }
        if consumed == 0 {
            return Err((4, 0));
        }
        Ok(Outcome {
            state: vec![],
            last: last.to_vec(),
            emitted: consumed,
            consumed,
            memory: 2 * std::mem::size_of_val(&last)
                + footprint(&state)
                + std::mem::size_of::<Outcome>(),
        })
    }
    pub fn drive(&self, rows: &Value, mut step: impl FnMut(Event) -> R<Receipt>) -> R<Outcome> {
        if self.mask == 0 || !self.view.is_multiple_of(2) {
            return Err((26, 4));
        }
        self.evaluate::<64, false, _, _, _>(
            self.input(rows)?.iter().map(Ok),
            |_, _, _| Ok(()),
            true,
            false,
            Some(&mut step),
        )
    }
    fn evaluate<const N: usize, const COMPACT: bool, I, F, T: AsRef<[u64]>>(
        &self,
        rows: I,
        mut emit: F,
        fast: bool,
        project: bool,
        mut step: Option<&mut dyn FnMut(Event) -> R<Receipt>>,
    ) -> R<Outcome>
    where
        I: IntoIterator<Item = R<T>>,
        F: FnMut(usize, Option<Event>, &[u64]) -> R<()>,
    {
        let direct = fast && self.program.direct();
        if direct && step.is_none() && !project {
            let book = Book::<N, COMPACT>::default();
            return if self.view % 2 == 1 {
                self.scan(rows, emit, book, Book::apply_audit, Book::memory)
            } else {
                self.scan(rows, emit, book, Book::apply, Book::memory)
            };
        }
        let expanded = (!direct).then(|| self.program.expand()).transpose()?;
        let arity = expanded.as_ref().map_or(0, |p| p.arity());
        let mut kernel = expanded.as_ref().map(|p| p.kernel()).transpose()?;
        let nodes = self.program.size().0;
        let mut book = Book::<N, COMPACT>::default();
        let mut total = 0;
        let mut state = self.seed.clone();
        let mut last = vec![];
        let mut args = [0u64; 139];
        let prefix = self.width + state.len();
        let mut emitted = 0;
        let mut consumed = 0;
        for (idx, row) in rows.into_iter().enumerate() {
            if idx >= MAX_EVENTS || (idx + 1) * nodes > 1 << 24 {
                return Err((4, idx));
            }
            let row = row?;
            let input = row.as_ref();
            if input.len() != self.width {
                return Err((25, idx));
            }
            consumed += 1;
            let tail = if let Some(k) = kernel.as_mut() {
                args[..self.width].copy_from_slice(input);
                args[self.width..prefix].copy_from_slice(&state);
                if self.mask != 0 {
                    args[prefix..prefix + last.len()].copy_from_slice(&last);
                }
                let output = k.apply(&args[..arity]).map_err(|(e, _)| (e, idx))?;
                if output[0] == 0 {
                    continue;
                }
                let (next, values) = output[1..].split_at(state.len());
                state.copy_from_slice(next);
                values
            } else {
                input
            };
            last.clear();
            let action = if self.mask == 0 {
                last.extend_from_slice(tail);
                if self.view < 2 {
                    emit(idx, None, tail)?
                }
                emitted += 1;
                continue;
            } else {
                let action: Event = tail.try_into().map_err(|_| (27, idx))?;
                let [op, ..] = action;
                if op > 7 || self.mask & (1 << op) == 0 {
                    return Err((26, idx));
                }
                if project {
                    last.extend(Self::credit(&mut total, action));
                } else {
                    let r = match step.as_mut() {
                        Some(f) => f(action)?,
                        None => book.apply(action)?,
                    };
                    if self.view % 2 == 1 {
                        last.extend(book.audit(r[0]))
                    } else {
                        last.extend(r)
                    }
                }
                if last[0] == 0 && !direct {
                    state.copy_from_slice(&args[self.width..prefix])
                }
                Some(action)
            };
            if self.view < 2 {
                emit(idx, action, &last)?
            }
            emitted += 1;
        }
        if consumed == 0 {
            return Err((4, 0));
        }
        let memory = book.memory()
            + std::mem::size_of_val(&kernel)
            + 8 * (state.capacity() + last.capacity() + args.len())
            + kernel.as_ref().map_or(0, |k| k.memory());
        Ok(Outcome {
            state,
            last,
            consumed,
            emitted,
            memory,
        })
    }
}

include!("flow/rows.rs");
