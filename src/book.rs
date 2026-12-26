use crate::R;
use serde_json::{Value, json};

pub const MAX_EVENTS: usize = 65536;
pub type Event = [u64; 4];
pub type Receipt = [u64; 11];
type Purse = [u64; 2];
#[derive(Clone, Copy, Default)]
struct Claim {
    owner: u16,
    phase: u8,
    free: u32,
    earned: u32,
}
impl Claim {
    fn reward(self) -> Purse {
        [self.free as u64, self.earned as u64]
    }
}
struct Pages<T, const N: usize>(Vec<Option<Box<[T; N]>>>, Vec<u16>, Vec<T>);
impl<T: Copy + Default, const N: usize> Pages<T, N> {
    fn empty() -> Self {
        Self(vec![], vec![], vec![])
    }
    fn get(&self, key: usize) -> T {
        if N == 0 {
            if self.1.is_empty() {
                return T::default();
            }
            let i = self.1[key] as usize;
            return if key != 0 && i == 0 {
                T::default()
            } else {
                self.2[i]
            };
        }
        self.0
            .get(key / N)
            .and_then(Option::as_deref)
            .map_or_else(T::default, |block| block[key % N])
    }
    fn put(&mut self, key: usize, v: T) {
        if N == 0 {
            if self.1.is_empty() {
                self.1.resize(65536, 0);
                self.2.push(T::default())
            }
            if key != 0 && self.1[key] == 0 {
                self.1[key] = self.2.len() as u16;
                self.2.push(v)
            } else {
                self.2[self.1[key] as usize] = v
            }
            return;
        }
        if key / N >= self.0.len() {
            let end = key / N + 1;
            if end > self.0.capacity() {
                self.0.reserve_exact(
                    (self.0.capacity() * 2).max(end).min(65536usize.div_ceil(N)) - self.0.len(),
                );
            }
            self.0.resize_with(end, || None)
        }
        self.0[key / N].get_or_insert_with(|| Box::new([T::default(); N]))[key % N] = v;
    }
    fn footprint(&self) -> usize {
        self.1.capacity() * 2
            + self.2.capacity() * std::mem::size_of::<T>()
            + self.0.capacity() * std::mem::size_of::<Option<Box<[T; N]>>>()
            + self.0.iter().flatten().count() * std::mem::size_of::<[T; N]>()
    }
}

pub struct Book<const N: usize = 64> {
    accounts: Pages<Purse, N>,
    claims: Pages<Claim, N>,
    fees: Purse,
    withdrawn: u64,
    issued: u64,
    held: u64,
    cursor: usize,
}
impl<const N: usize> Default for Book<N> {
    fn default() -> Self {
        const { assert!(N <= 1024) }
        Self {
            accounts: Pages::empty(),
            claims: Pages::empty(),
            fees: [0, 0],
            withdrawn: 0,
            issued: 0,
            held: 0,
            cursor: 0,
        }
    }
}

fn take([free, earned]: &mut Purse, n: u64) -> Option<Purse> {
    let first = (*free).min(n);
    let last = n - first;
    *earned = earned.checked_sub(last)?;
    *free -= first;
    Some([first, last])
}
fn add(to: &mut Purse, p: Purse) {
    to[0] += p[0];
    to[1] += p[1]
}

impl<const N: usize> Book<N> {
    pub fn audit(&self, ok: u64) -> [u64; 8] {
        let fees = self.fees[0] + self.fees[1];
        let people = self.issued - self.withdrawn - fees - self.held;
        [
            ok,
            self.issued,
            people,
            self.held,
            fees,
            0,
            self.withdrawn,
            1,
        ]
    }
    pub fn memory(&self) -> usize {
        std::mem::size_of::<Self>() + self.accounts.footprint() + self.claims.footprint()
    }
    pub fn apply(&mut self, event: Event) -> R<Receipt> {
        if self.cursor >= MAX_EVENTS {
            return Err((4, self.cursor));
        }
        self.cursor += 1;
        Ok(self.transact(event).unwrap_or_default())
    }
    fn transact(&mut self, [op, who, arg, n]: Event) -> Option<Receipt> {
        if who > 65535 || arg > 65535 || n > 1_000_000_000 {
            return None;
        }
        let (a, b) = (who as usize, arg as usize);
        let mut p = self.accounts.get(a);
        let mut q = [0, 0];
        let mut claim = Claim::default();
        match op {
            0 if arg == 0 && n == 0 => (),
            1 if n == 0 => claim = self.claims.get(b),
            2 | 3 if arg == 0 && n > 0 => {
                p[usize::from(op == 2)] += n;
                self.issued += n
            }
            4 if arg == 0 && n > 0 => {
                p[1] = p[1].checked_sub(n)?;
                self.withdrawn += n;
            }
            5 if n >= 2 && self.claims.get(b).phase == 0 => {
                let [free, earned] = take(&mut p, n)?;
                self.held += n;
                claim = Claim {
                    owner: who as u16,
                    phase: 1,
                    free: free as u32,
                    earned: earned as u32,
                };
                self.claims.put(b, claim);
            }
            6 if n == 0 => {
                let old = self.claims.get(b);
                if old.phase != 1 || old.owner as u64 != who {
                    return None;
                }
                add(&mut p, old.reward());
                self.held -= old.free as u64 + old.earned as u64;
                claim = Claim {
                    phase: 2,
                    owner: old.owner,
                    ..Claim::default()
                };
                self.claims.put(b, claim);
            }
            7 if n >= 2 && who != arg => {
                let mut paid = take(&mut p, n)?;
                let fee = take(&mut paid, n.div_ceil(20))?;
                q = self.accounts.get(b);
                add(&mut q, paid);
                add(&mut self.fees, fee);
                self.accounts.put(b, q);
            }
            _ => return None,
        }
        if op >= 2 {
            self.accounts.put(a, p)
        }
        Some([
            1,
            p[0],
            p[1],
            claim.phase as u64,
            claim.free as u64,
            claim.earned as u64,
            q[0],
            q[1],
            self.fees[0],
            self.fees[1],
            self.withdrawn,
        ])
    }
}

pub(crate) fn event(row: &Value, index: usize) -> R<Event> {
    let cells = row.as_array().filter(|v| v.len() == 4).ok_or((27, index))?;
    let mut evt = [0; 4];
    for (w, v) in evt.iter_mut().zip(cells) {
        *w = v.as_u64().ok_or((27, index))?
    }
    Ok(evt)
}
pub(super) fn run(events: &Value) -> R<Value> {
    let rows = events.as_array().ok_or((27, 1))?;
    if !(1..=MAX_EVENTS).contains(&rows.len()) {
        return Err((4, rows.len()));
    }
    let mut book = Book::<64>::default();
    let mut out = Vec::with_capacity(rows.len());
    for (idx, row) in rows.iter().enumerate() {
        out.push(json!(book.apply(event(row, idx)?)?));
    }
    Ok(json!([38, out]))
}
