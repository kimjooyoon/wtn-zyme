use super::{
    MAX_EVENTS, R, Value, json, post,
    program::{self, Grant},
};
use serde::Deserialize;
use sha2::{Digest, Sha256};

pub type Offer = (u16, u32, u8);
type Words = [u64; 7];
type Stats = [u64; 5];
const MAX_BOND: u64 = 4_000_000_000;

#[derive(Clone, Copy)]
pub struct Policy(Words);

impl Policy {
    pub fn parse(v: &Value) -> R<Self> {
        let words = Words::deserialize(v).map_err(|_| (27, 3))?;
        let [actor, kind, lo, hi, budget, step, n] = words;
        if actor > 65535
            || kind > 2
            || lo > hi
            || hi > 65535
            || !(8..=MAX_BOND * 65536).contains(&budget)
            || !(8..=MAX_BOND).contains(&step)
            || !(1..=65536).contains(&n)
        {
            return Err((27, 3));
        }
        Ok(Self(words))
    }

    pub fn range(self) -> (u16, std::ops::RangeInclusive<u16>) {
        let [actor, _, lo, hi, ..] = self.0;
        (actor as u16, lo as u16..=hi as u16)
    }

    fn need(self, total: u64, peak: u64, n: u64) -> Grant {
        let [a, _, lo, hi, ..] = self.0;
        [259, a, a, lo, hi, 0, 0, total, peak, n]
    }

    pub fn read(self, grant: &Grant) -> R<()> {
        let mut need = self.ceiling();
        need[0] = 3;
        if grant[0] != 3 || !program::covers_claims(need, grant) {
            return Err((18, 0));
        }
        Ok(())
    }

    pub fn ceiling(self) -> Grant {
        let [.., budget, step, n] = self.0;
        self.need(budget, step, n)
    }

    pub fn choose(self, pin: &[u8; 32], available: u64, mut offers: Vec<Offer>) -> R<Choice> {
        let [actor, kind, lo, hi, budget, step, count] = self.0;
        if offers.len() as u64 > hi - lo + 1 {
            return Err((4, 4));
        }
        let mut seen = [0u64; 1024];
        for (i, &(id, bond, side)) in offers.iter().enumerate() {
            let slot = &mut seen[usize::from(id / 64)];
            let bit = 1u64 << (id % 64);
            if *slot & bit != 0
                || !(lo..=hi).contains(&u64::from(id))
                || side > 1
                || !post::valid_claim([8, actor, id.into(), bond.into()])
            {
                return Err((27, i));
            }
            *slot |= bit;
        }
        offers.retain(|&(_, bond, side)| {
            u64::from(bond) <= step && (kind == 2 || kind == u64::from(side))
        });
        let eligible = offers.len() as u64;
        let cap = budget.min(available);
        let take = offers.len().min(count as usize);
        let key = |&(id, bond, _): &Offer| (bond, id);
        if take < offers.len() {
            offers.select_nth_unstable_by_key(take, key);
            offers.truncate(take + 1);
        }
        offers.sort_unstable_by_key(key);
        let mut used = 0;
        let mut assigned = 0;
        let mut len = 0;
        let mut total = 0;
        let mut digest = Sha256::new();
        for &(id, bond, side) in &offers {
            if used == take || total + u64::from(bond) > cap {
                break;
            }
            used += 1;
            total += u64::from(bond);
            assigned += u64::from(side);
            len += width(actor) + digits(id.into());
            digest.update(id.to_le_bytes());
            digest.update(bond.to_le_bytes());
            digest.update([side]);
        }
        if used == 0 {
            return Err((7, 0));
        }
        let next = offers.get(used).map_or(0, |p| u64::from(p.1));
        offers.truncate(used);
        let need = self.need(total, u64::from(offers[used - 1].1), used as u64);
        let stats = [eligible, assigned, cap, next, len];
        let draft = self.seal(pin, &digest.finalize().into(), need, stats)?;
        Ok(Choice { draft, offers })
    }

    fn seal(self, pin: &[u8; 32], digest: &[u8; 32], need: Grant, stats: Stats) -> R<Value> {
        let data = json!([self.0, hex::encode(digest), need, stats]);
        let bytes = serde_json::to_vec(&data).map_err(|_| (13, 0))?;
        let tag = post::Binding::new(92, pin, &bytes).finish();
        Ok(json!([
            64,
            90,
            [92, 3, hex::encode(pin), hex::encode(tag)],
            data
        ]))
    }
}

fn digits(n: u64) -> u64 {
    u64::from(n.max(1).ilog10() + 1)
}
fn width(a: u64) -> u64 {
    10 + digits(a)
}

pub struct Choice {
    pub draft: Value,
    pub offers: Vec<Offer>,
}

impl Choice {
    pub fn page(&self, at: usize, take: usize) -> R<Value> {
        if at >= self.offers.len() || !(1..=32).contains(&take) {
            return Err((4, 0));
        }
        let end = self.offers.len().min(at + take);
        Ok(json!([
            64,
            94,
            self.draft[2][3],
            at,
            &self.offers[at..end],
            (end < self.offers.len()).then_some(end)
        ]))
    }
}

pub(super) fn plan(rev: &Value, p: &Value, cash: &Value, rows: &Value) -> R<Value> {
    let rows = rows
        .as_array()
        .filter(|r| r.len() <= MAX_EVENTS)
        .ok_or((4, 5))?;
    let offers = rows
        .iter()
        .enumerate()
        .map(|(i, v)| Offer::deserialize(v).map_err(|_| (27, i)))
        .collect::<R<Vec<_>>>()?;
    Ok(Policy::parse(p)?
        .choose(&post::revision(rev)?, cash.as_u64().ok_or((27, 4))?, offers)?
        .draft)
}

pub fn review(draft: &Value, expected: &[u8; 32], tag: &[u8; 32], grant: &Grant) -> R<Policy> {
    let data = &draft[3];
    let policy = Policy::parse(&data[0])?;
    let [a, kind, lo, hi, budget, step, count] = policy.0;
    let digest = post::revision(&data[1])?;
    let need = Grant::deserialize(&data[2]).map_err(|_| (27, 2))?;
    let stats = Stats::deserialize(&data[3]).map_err(|_| (27, 3))?;
    let [eligible, assigned, cap, next, len] = stats;
    let [.., total, peak, n] = need;
    if !(1..=count).contains(&n)
        || n > eligible
        || eligible > hi - lo + 1
        || assigned > n
        || (kind == 0 && assigned != 0)
        || (kind == 1 && assigned != n)
        || !post::valid_claim([8, a, lo, peak])
        || peak > step
        || total > cap
        || cap > budget
        || !total.is_multiple_of(4)
        || total < peak + 8 * (n - 1)
        || total > n * peak
        || (n == eligible) != (next == 0)
        || (next != 0
            && (next < peak
                || next > step
                || !next.is_multiple_of(4)
                || (n < count && total + next <= cap)))
        || len < n * (width(a) + digits(lo))
        || len > n * (width(a) + digits(hi))
        || need != policy.need(total, peak, n)
    {
        return Err((31, 3));
    }
    if post::revision(&draft[2][2])? != *expected {
        return Err((19, 0));
    }
    if post::revision(&draft[2][3])? != *tag
        || *draft != policy.seal(expected, &digest, need, stats)?
    {
        return Err((31, 2));
    }
    if !program::covers_claims(need, grant) {
        return Err((18, 0));
    }
    Ok(policy)
}

pub(crate) fn prepare(draft: &Value, tag: &Value, grant: &Value) -> R<Value> {
    let grant = Grant::deserialize(grant).map_err(|_| (27, 4))?;
    review(
        draft,
        &post::revision(&draft[2][2])?,
        &post::revision(tag)?,
        &grant,
    )?;
    envelope(draft, serde_json::to_string(draft).map_err(|_| (13, 0))?)
}

pub fn unchanged(mut source: impl std::io::Read, expected: &[u8; 32]) -> R<()> {
    let mut bytes = [0u8; 16384];
    let mut hash = Sha256::new();
    loop {
        let n = source.read(&mut bytes).map_err(|_| (10, 0))?;
        if n == 0 {
            break;
        }
        hash.update(&bytes[..n]);
    }
    if <[u8; 32]>::from(hash.finalize()) != *expected {
        return Err((19, 0));
    }
    Ok(())
}

pub fn approve(draft: &Value, pin: &[u8; 32], tag: &Value, grant: &Value) -> R<()> {
    let authority = Grant::deserialize(grant).map_err(|_| (27, 4))?;
    review(draft, pin, &post::revision(tag)?, &authority)?;
    if grant != &draft[3][2] {
        return Err((18, 0));
    }
    Ok(())
}

pub(crate) fn seal_approval(draft: &Value, tag: &Value, grant: &Value) -> R<Value> {
    approve(draft, &post::revision(&draft[2][2])?, tag, grant)?;
    let mut frame = serde_json::to_string(&json!([92, tag, grant])).map_err(|_| (13, 0))?;
    frame.push('\n');
    envelope(draft, frame)
}

fn envelope(draft: &Value, frame: String) -> R<Value> {
    let data = &draft[3];
    let len = data[3][4].as_u64().ok_or((27, 2))?;
    let actor = data[0][0].as_u64().ok_or((27, 2))?;
    Ok(json!([
        64,
        draft[2],
        [data[2][9], data[2][7], 1, len, len + width(actor)],
        frame
    ]))
}
