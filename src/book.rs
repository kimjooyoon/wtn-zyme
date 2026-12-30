mod balances;
pub mod cycle;
pub mod decision;
pub mod draft;
pub mod effects;
pub mod fused;
pub mod held;
mod index;
pub mod market;
pub mod period;
pub mod phase;
pub mod post;
pub mod program;
pub mod scatter;
pub mod selection;
pub(crate) mod series;
pub mod tape;
use crate::R;
use serde_json::{Value, json};

pub const MAX_EVENTS: usize = 65536;
pub(crate) fn fee(amount: u64) -> u64 {
    amount.div_ceil(20)
}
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
struct Delta {
    actor: Purse,
    target: Purse,
    claim: Claim,
    fees: Purse,
    withdrawn: u64,
    held: u64,
    issued: u64,
}
impl Delta {
    fn receipt(&self) -> Receipt {
        [
            1,
            self.actor[0],
            self.actor[1],
            self.claim.phase as u64,
            self.claim.free as u64,
            self.claim.earned as u64,
            self.target[0],
            self.target[1],
            self.fees[0],
            self.fees[1],
            self.withdrawn,
        ]
    }
}
#[derive(Clone)]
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

#[derive(Clone, Default)]
struct Retired {
    prefix: usize,
    bits: Vec<u64>,
    pending: Option<(usize, Claim)>,
}
impl Retired {
    fn contains(&self, id: usize) -> bool {
        id < self.prefix
            || self
                .bits
                .get(id / 64)
                .is_some_and(|x| x & (1 << (id % 64)) != 0)
    }
    fn insert(&mut self, id: usize) {
        if self.pending.is_some_and(|(key, _)| key == id) {
            self.pending = None
        }
        if id == self.prefix {
            self.prefix += 1;
            while self.contains(self.prefix) {
                self.prefix += 1
            }
        } else {
            if self.bits.len() <= id / 64 {
                self.bits.resize(id / 64 + 1, 0)
            }
            self.bits[id / 64] |= 1 << (id % 64)
        }
    }
}
#[derive(Clone)]
pub struct Book<const N: usize = 64, const COMPACT: bool = false> {
    retired: Retired,
    accounts: Pages<Purse, N>,
    narrow: index::Index,
    packed: balances::Balances<N>,
    claims: Pages<Claim, N>,
    fees: Purse,
    withdrawn: u64,
    issued: u64,
    held: u64,
    cursor: usize,
}
impl<const N: usize, const COMPACT: bool> Default for Book<N, COMPACT> {
    fn default() -> Self {
        const { assert!(N <= 1024) }
        Self {
            retired: Retired::default(),
            accounts: Pages::empty(),
            narrow: index::Index::default(),
            packed: balances::Balances::default(),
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

impl<const N: usize, const COMPACT: bool> Book<N, COMPACT> {
    pub fn len(&self) -> usize {
        self.cursor
    }
    pub fn is_empty(&self) -> bool {
        self.cursor == 0
    }
    pub fn balance(&self, who: u16) -> [u64; 2] {
        if COMPACT {
            if N > 0 {
                return self.packed.get(who as usize);
            }
            return self.narrow.get(who);
        }
        self.accounts.get(who as usize)
    }
    fn put_balance(&mut self, who: usize, p: Purse) {
        if COMPACT {
            if N > 0 {
                return self.packed.put(who, p);
            }
            return self.narrow.put(who as u16, p);
        }
        self.accounts.put(who, p)
    }
    fn claim(&self, id: usize) -> Claim {
        if COMPACT {
            if self.retired.contains(id) {
                return Claim {
                    phase: 2,
                    ..Claim::default()
                };
            }
            if let Some((key, c)) = self.retired.pending
                && key == id
            {
                return c;
            }
        }
        self.claims.get(id)
    }
    fn save(&mut self, id: usize, value: Claim) {
        if !COMPACT {
            self.claims.put(id, value)
        } else if value.phase == 2 {
            self.retired.insert(id)
        } else if let Some((old, c)) = self.retired.pending.replace((id, value)) {
            self.claims.put(old, c)
        }
    }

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
        std::mem::size_of::<Self>()
            + self.accounts.footprint()
            + self.narrow.footprint()
            + self.packed.bytes()
            + self.claims.footprint()
            + 8 * self.retired.bits.capacity()
    }
    pub fn observe(&self, event: Event) -> Receipt {
        if event[0] > 1 {
            return [0; 11];
        }
        self.prepare(event).map_or([0; 11], |d| d.receipt())
    }
    pub fn apply(&mut self, event: Event) -> R<Receipt> {
        Ok(self.advance(event)?.map_or([0; 11], |d| d.receipt()))
    }
    pub(super) fn apply_audit(&mut self, event: Event) -> R<[u64; 8]> {
        let ok = self.advance(event)?.is_some();
        Ok(self.audit(u64::from(ok)))
    }
    #[inline(always)]
    fn advance(&mut self, event: Event) -> R<Option<Delta>> {
        if self.cursor >= MAX_EVENTS {
            return Err((4, self.cursor));
        }
        self.cursor += 1;
        let Some(d) = self.prepare(event) else {
            return Ok(None);
        };
        let [op, who, arg, _] = event;
        if op >= 2 {
            self.put_balance(who as usize, d.actor);
            match op {
                5 | 6 => self.save(arg as usize, d.claim),
                7 => self.put_balance(arg as usize, d.target),
                _ => (),
            }
            self.fees = d.fees;
            self.issued = d.issued;
            self.held = d.held;
            self.withdrawn = d.withdrawn;
        }
        Ok(Some(d))
    }
    pub fn accepts(&self, event: Event) -> bool {
        self.cursor < MAX_EVENTS && self.prepare(event).is_some()
    }
    #[inline(always)]
    fn prepare(&self, [op, who, arg, n]: Event) -> Option<Delta> {
        let (mut fees, mut held, mut issued, mut withdrawn) =
            (self.fees, self.held, self.issued, self.withdrawn);
        if who > 65535 || arg > 65535 || n > 1_000_000_000 {
            return None;
        }
        let b = arg as usize;
        let mut p = self.balance(who as u16);
        let mut q = [0, 0];
        let mut claim = Claim::default();
        match op {
            0 if arg == 0 && n == 0 => (),
            1 if n == 0 => claim = self.claim(b),
            2 | 3 if arg == 0 && n > 0 => {
                p[usize::from(op == 2)] += n;
                issued += n
            }
            4 if arg == 0 && n > 0 => {
                p[1] = p[1].checked_sub(n)?;
                withdrawn += n;
            }
            5 if n >= 2 && self.claim(b).phase == 0 => {
                let [free, earned] = take(&mut p, n)?;
                held += n;
                claim = Claim {
                    owner: who as u16,
                    phase: 1,
                    free: free as u32,
                    earned: earned as u32,
                };
            }
            6 if n == 0 => {
                let old = self.claim(b);
                if old.phase != 1 || old.owner as u64 != who {
                    return None;
                }
                add(&mut p, old.reward());
                held -= old.free as u64 + old.earned as u64;
                claim = Claim {
                    phase: 2,
                    owner: old.owner,
                    ..Claim::default()
                };
            }
            7 if n >= 2 && who != arg => {
                let mut paid = take(&mut p, n)?;
                let fee = take(&mut paid, fee(n))?;
                q = self.balance(arg as u16);
                add(&mut q, paid);
                add(&mut fees, fee);
            }
            _ => return None,
        }
        Some(Delta {
            actor: p,
            target: q,
            claim,
            fees,
            held,
            issued,
            withdrawn,
        })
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
pub(super) fn run<const N: usize, const COMPACT: bool>(events: &Value) -> R<Value> {
    let rows = events.as_array().ok_or((27, 1))?;
    if !(1..=MAX_EVENTS).contains(&rows.len()) {
        return Err((4, rows.len()));
    }
    let mut book = Book::<N, COMPACT>::default();
    let mut out = Vec::with_capacity(rows.len());
    for (idx, row) in rows.iter().enumerate() {
        out.push(json!(book.apply(event(row, idx)?)?));
    }
    Ok(Value::Array(vec![json!(38), Value::Array(out)]))
}
